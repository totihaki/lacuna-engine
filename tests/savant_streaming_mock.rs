use mimir_savant_bridge::models::{LockedDossier, Pass1EntityOutput};
use mimir_savant_bridge::savant::{ReasoningEffort, SavantClient, SavantError};
use serde_json::json;
use std::collections::HashSet;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn make_dossier(batch_id: &str) -> LockedDossier {
    LockedDossier {
        batch_id: batch_id.to_string(),
        total_tokens: 120_000,
        serialized_prefix: "=== DOC_ID: DOC-001 ===\nTest content mentioning BIS Basel.\n"
            .to_string(),
        valid_doc_ids: HashSet::from(["DOC-001".to_string()]),
    }
}

fn sse_body_for_pass1(cached_tokens: u64, finish_reason: &str, content_json: &str) -> String {
    let split = content_json.len() / 2;
    let part1 = &content_json[..split];
    let part2 = &content_json[split..];

    let chunk1 = json!({
        "id": "chatcmpl-mock",
        "choices": [{
            "index": 0,
            "delta": { "role": "assistant", "content": part1 },
            "finish_reason": null
        }]
    });
    let chunk2 = json!({
        "id": "chatcmpl-mock",
        "choices": [{
            "index": 0,
            "delta": { "content": part2 },
            "finish_reason": finish_reason
        }]
    });
    let usage_chunk = json!({
        "id": "chatcmpl-mock",
        "choices": [],
        "usage": {
            "prompt_tokens": 120000,
            "completion_tokens": 180,
            "prompt_tokens_details": { "cached_tokens": cached_tokens },
            "completion_tokens_details": { "reasoning_tokens": 64 }
        }
    });

    format!(
        "data: {}\n\ndata: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        chunk1, chunk2, usage_chunk
    )
}

#[tokio::test]
async fn sse_streaming_cache_headers_and_parsing() {
    let server = MockServer::start().await;
    let payload_json = json!({
        "entities": [{
            "canonical_name": "Bank for International Settlements",
            "entity_type": "Organization",
            "aliases": ["BIS"]
        }],
        "mentions": [{
            "doc_id": "DOC-001",
            "canonical_name": "Bank for International Settlements",
            "confidence": 0.99
        }]
    })
    .to_string();

    let sse = sse_body_for_pass1(119_500, "stop", &payload_json);

    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer mock-secret"))
        .and(header("x-session-id", "batch-sse-01"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(sse),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = SavantClient::new("mock-secret")
        .unwrap()
        .with_base_url(format!("{}/v1/chat/completions", server.uri()));
    let dossier = make_dossier("batch-sse-01");

    let (out, tel): (Pass1EntityOutput, _) = client
        .run_needle_probe(
            &dossier,
            "mock_pass1",
            "Extract entities",
            ReasoningEffort::Low,
            json!({"type": "json_object"}),
        )
        .await
        .expect("SSE stream should parse cleanly");

    assert_eq!(out.entities.len(), 1);
    assert_eq!(out.mentions[0].doc_id, "DOC-001");
    assert_eq!(tel.prompt_tokens, 120_000);
    assert_eq!(tel.cached_tokens, 119_500);
    assert_eq!(tel.reasoning_tokens, 64);
}

#[tokio::test]
async fn sse_retries_429_and_detects_truncation() {
    let server = MockServer::start().await;

    // 1st call: 429 rate limit -> client backs off 5s and retries
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(429).set_body_string("rate limited"))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    // 2nd call: finish_reason = "length" -> triggers TruncatedByReasoning error cleanly
    let truncated_sse = sse_body_for_pass1(120_000, "length", "{}");
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(truncated_sse),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = SavantClient::new("mock-secret")
        .unwrap()
        .with_base_url(format!("{}/v1/chat/completions", server.uri()));
    let dossier = make_dossier("batch-retry-trunc");

    let err = client
        .run_needle_probe::<Pass1EntityOutput>(
            &dossier,
            "mock_trunc",
            "Extract entities",
            ReasoningEffort::Low,
            json!({"type": "json_object"}),
        )
        .await
        .expect_err("Expected TruncatedByReasoning after 429 retry");

    match err {
        SavantError::TruncatedByReasoning {
            finish_reason,
            reasoning_tokens,
        } => {
            assert_eq!(finish_reason, "length");
            assert_eq!(reasoning_tokens, 64);
        }
        other => panic!("Unexpected error variant: {other:?}"),
    }
}
