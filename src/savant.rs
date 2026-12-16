use crate::models::{
    LockedDossier, Pass1EntityOutput, Pass2FramingOutput, Pass3OmissionOutput,
};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use thiserror::Error;
use tracing::{info, warn};

pub const SAVANT_BASE_URL: &str = "https://api.subq.ai/v1/chat/completions";
pub const SAVANT_MODEL: &str = "subq-savant-1.4";
pub const DEFAULT_MAX_TOKENS: u32 = 24_576;

#[derive(Debug, Error)]
pub enum SavantError {
    #[error("Invalid API key header characters")]
    InvalidApiKey,
    #[error("HTTP transport error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("SubQ API returned HTTP {status}: {body}")]
    ApiStatus { status: u16, body: String },
    #[error("Savant exhausted max_tokens during hidden reasoning (finish_reason={finish_reason}, reasoning_tokens={reasoning_tokens})")]
    TruncatedByReasoning {
        finish_reason: String,
        reasoning_tokens: u64,
    },
    #[error("Empty choices array in SubQ response")]
    EmptyResponse,
    #[error("Strict JSON deserialization failed: {0}")]
    JsonParse(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningEffort {
    Low,
    High,
    Max,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct PassTelemetry {
    pub batch_id: String,
    pub tier_label: String,
    pub pass_name: String,
    pub model: String,
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub completion_tokens: u64,
    pub reasoning_tokens: u64,
    pub ttft_ms: u128,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynthesisBundle {
    pub pass1: Pass1EntityOutput,
    pub pass2: Pass2FramingOutput,
    pub pass3: Pass3OmissionOutput,
    pub telemetry: Vec<PassTelemetry>,
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<Message<'a>>,
    max_tokens: u32,
    temperature: f32,
    reasoning_effort: ReasoningEffort,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prompt_cache_key: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<Value>,
}

#[derive(Deserialize)]
struct StreamChunk {
    #[serde(default)]
    choices: Vec<StreamChoice>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct StreamChoice {
    #[serde(default)]
    delta: StreamDelta,
    finish_reason: Option<String>,
}

#[derive(Deserialize, Default)]
struct StreamDelta {
    content: Option<String>,
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Choice {
    message: ChoiceMessage,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct ChoiceMessage {
    content: Option<String>,
}

#[derive(Deserialize, Default)]
struct Usage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
    #[serde(default)]
    prompt_tokens_details: PromptTokensDetails,
    #[serde(default)]
    completion_tokens_details: CompletionTokensDetails,
}

#[derive(Deserialize, Default)]
struct PromptTokensDetails {
    #[serde(default)]
    cached_tokens: u64,
}

#[derive(Deserialize, Default)]
struct CompletionTokensDetails {
    #[serde(default)]
    reasoning_tokens: u64,
}

pub struct SavantClient {
    http: reqwest::Client,
    api_key: String,
    base_url: String,
    max_tokens: u32,
}

impl SavantClient {
    pub fn new(api_key: impl Into<String>) -> Result<Self, SavantError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(900))
            .connect_timeout(Duration::from_secs(30))
            .tcp_keepalive(Duration::from_secs(30))
            .build()?;

        Ok(Self {
            http,
            api_key: api_key.into(),
            base_url: SAVANT_BASE_URL.to_string(),
            max_tokens: DEFAULT_MAX_TOKENS,
        })
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    pub fn with_max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = max_tokens.max(16_384);
        self
    }

    /// Lightweight connectivity check against SubQ Savant 1.4.
    pub async fn smoke_test(&self) -> Result<(String, PassTelemetry), SavantError> {
        let start = Instant::now();
        let payload = ChatRequest {
            model: SAVANT_MODEL,
            messages: vec![Message {
                role: "user",
                content: "Reply with exactly one word: OPERATIONAL",
            }],
            max_tokens: 16_384,
            temperature: 1.0,
            reasoning_effort: ReasoningEffort::Low,
            stream: false,
            stream_options: None,
            prompt_cache_key: None,
            response_format: None,
        };

        let headers = build_auth_headers(&self.api_key, None)?;

        let resp = self
            .http
            .post(&self.base_url)
            .headers(headers)
            .json(&payload)
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(SavantError::ApiStatus {
                status: status.as_u16(),
                body,
            });
        }

        let parsed: ChatResponse = resp.json().await?;
        let usage = parsed.usage.unwrap_or_default();
        let choice = parsed
            .choices
            .into_iter()
            .next()
            .ok_or(SavantError::EmptyResponse)?;
        let finish_reason = choice.finish_reason.unwrap_or_else(|| "unknown".into());

        let elapsed_ms = start.elapsed().as_millis();
        let telemetry = PassTelemetry {
            batch_id: "smoke_test".to_string(),
            tier_label: "smoke".to_string(),
            pass_name: "smoke_test".to_string(),
            model: SAVANT_MODEL.to_string(),
            prompt_tokens: usage.prompt_tokens,
            cached_tokens: usage.prompt_tokens_details.cached_tokens,
            completion_tokens: usage.completion_tokens,
            reasoning_tokens: usage.completion_tokens_details.reasoning_tokens,
            ttft_ms: elapsed_ms,
            elapsed_ms,
        };

        if finish_reason != "stop" {
            return Err(SavantError::TruncatedByReasoning {
                finish_reason,
                reasoning_tokens: telemetry.reasoning_tokens,
            });
        }

        let content = choice.message.content.unwrap_or_default();
        Ok((content, telemetry))
    }

    /// Runs Pass 1 (cold load), Pass 2 (cached), and Pass 3 (cached) sequentially
    /// against the locked dossier prefix using default propaganda/omission prompts.
    pub async fn run_three_pass_synthesis(
        &self,
        dossier: &LockedDossier,
        canonical_glossary: &str,
    ) -> Result<SynthesisBundle, SavantError> {
        let pass1_prompt = format!(
            "TASK: PASS 1 — GLOBAL ENTITY & COREFERENCE RESOLUTION.\n\
             Existing canonical glossary (reuse these exact names where applicable):\n{}\n\n\
             Identify the top 20 most significant persons, organizations, institutions, and legislative/treaty instruments across the dossier and up to 45 high-confidence mentions. \
             Merge variant surface forms and aliases under one canonical_name. \
             Emit mentions using ONLY exact DOC_ID strings from the dossier headers. Reason briefly and emit compact JSON.",
            canonical_glossary
        );
        let pass2_prompt = "TASK: PASS 2 — SYNCHRONIZED FRAMING & LEXICON PROPAGATION.\n\
             Scan the full chronological dossier for coordinated talking points, unusual shared metaphors, \
             shared dispatch narratives, or abrupt terminology shifts appearing across distinct outlets/dates within narrow time windows. \
             Identify up to 8 high-signal narrative frames. Record the earliest RFC3339 timestamp (first_seen_at) where each frame appears and list \
             all propagating_doc_ids using ONLY exact DOC_ID strings from the dossier headers. Reason briefly and emit compact JSON.";
        let pass3_prompt = "TASK: PASS 3 — STRUCTURAL OMISSION & CONTRADICTION MATRIX.\n\
             Compare primary records, official decrees, or detailed reports against competing outlet/chronicle accounts \
             in the dossier. Flag up to 8 material facts, caveats, or factual contradictions present in one source (primary_source_doc_id) that a specific \
             later or competing account (outlet_doc_id) omits or contradicts. Include a verbatim primary_quote and cite ONLY \
             exact DOC_ID strings from the dossier headers. Reason briefly and emit compact JSON.";

        self.run_three_pass_with_prompts(dossier, &pass1_prompt, pass2_prompt, pass3_prompt)
            .await
    }

    /// Runs custom 3-pass domain-specific prompts (used by Showcase Engines) sequentially
    /// against the cached prefix of a locked dossier.
    pub async fn run_three_pass_with_prompts(
        &self,
        dossier: &LockedDossier,
        pass1_prompt: &str,
        pass2_prompt: &str,
        pass3_prompt: &str,
    ) -> Result<SynthesisBundle, SavantError> {
        let mut telemetry = Vec::with_capacity(3);
        let tier_label = format!("~{}k_tokens", (dossier.total_tokens / 1000).max(1));

        let (pass1, t1): (Pass1EntityOutput, PassTelemetry) = self
            .execute_custom_pass(
                "pass1_entities",
                &tier_label,
                dossier,
                pass1_prompt,
                ReasoningEffort::Low,
                schema_pass1_entities(),
            )
            .await?;
        telemetry.push(t1);

        let (pass2, t2): (Pass2FramingOutput, PassTelemetry) = self
            .execute_custom_pass(
                "pass2_framing",
                &tier_label,
                dossier,
                pass2_prompt,
                ReasoningEffort::Low,
                schema_pass2_framing(),
            )
            .await?;
        telemetry.push(t2);

        let (pass3, t3): (Pass3OmissionOutput, PassTelemetry) = self
            .execute_custom_pass(
                "pass3_omissions",
                &tier_label,
                dossier,
                pass3_prompt,
                ReasoningEffort::Low,
                schema_pass3_omissions(),
            )
            .await?;
        telemetry.push(t3);

        Ok(SynthesisBundle {
            pass1,
            pass2,
            pass3,
            telemetry,
        })
    }

    /// Runs a custom JSON-schema analytical pass (e.g., needle recall probe or domain lens)
    /// against the cached prefix of a locked dossier.
    pub async fn run_needle_probe<T: DeserializeOwned>(
        &self,
        dossier: &LockedDossier,
        pass_name: &str,
        prompt: &str,
        effort: ReasoningEffort,
        response_format: Value,
    ) -> Result<(T, PassTelemetry), SavantError> {
        let tier_label = format!("~{}k_tokens", (dossier.total_tokens / 1000).max(1));
        self.execute_custom_pass(
            pass_name,
            &tier_label,
            dossier,
            prompt,
            effort,
            response_format,
        )
        .await
    }

    async fn execute_custom_pass<T: DeserializeOwned>(
        &self,
        pass_name: &str,
        tier_label: &str,
        dossier: &LockedDossier,
        task_instruction: &str,
        effort: ReasoningEffort,
        response_format: Value,
    ) -> Result<(T, PassTelemetry), SavantError> {
        let start = Instant::now();

        let system_prefix = "You are a forensic document analyst operating on a multi-source dossier. \
             Cite ONLY exact DOC_ID strings present in the '=== DOC_ID: ... ===' headers. \
             Never invent IDs. Output strictly valid JSON matching the provided schema.";

        let payload = ChatRequest {
            model: SAVANT_MODEL,
            messages: vec![
                Message {
                    role: "system",
                    content: system_prefix,
                },
                Message {
                    role: "user",
                    content: &dossier.serialized_prefix,
                },
                Message {
                    role: "user",
                    content: task_instruction,
                },
            ],
            max_tokens: self.max_tokens,
            temperature: 1.0,
            reasoning_effort: effort,
            stream: true,
            stream_options: Some(json!({ "include_usage": true })),
            prompt_cache_key: Some(&dossier.batch_id),
            response_format: Some(response_format),
        };

        let headers = build_auth_headers(&self.api_key, Some(&dossier.batch_id))?;

        let backoff_secs = [10u64, 25u64, 35u64];
        let mut last_err: Option<SavantError> = None;
        let mut final_content = String::new();
        let mut final_finish_reason = String::from("unknown");
        let mut final_usage = Usage::default();
        let mut ttft_ms: Option<u128> = None;

        for attempt in 0..=backoff_secs.len() {
            let attempt_start = Instant::now();
            match self
                .http
                .post(&self.base_url)
                .headers(headers.clone())
                .json(&payload)
                .send()
                .await
            {
                Ok(mut resp) => {
                    let status = resp.status();
                    if !status.is_success() {
                        let code = status.as_u16();
                        let body = resp.text().await.unwrap_or_default();
                        let retryable = code == 429 || code >= 500;
                        let err = SavantError::ApiStatus { status: code, body };
                        if retryable && attempt < backoff_secs.len() {
                            let wait = backoff_secs[attempt];
                            warn!(batch = %dossier.batch_id, pass = %pass_name, status = code, wait_secs = wait, "Retryable SubQ API status; backing off");
                            tokio::time::sleep(Duration::from_secs(wait)).await;
                            last_err = Some(err);
                            continue;
                        }
                        return Err(err);
                    }

                    final_content.clear();
                    final_finish_reason = String::from("unknown");
                    final_usage = Usage::default();
                    ttft_ms = None;

                    let mut sse_buf: Vec<u8> = Vec::new();
                    let mut stream_err: Option<SavantError> = None;

                    let mut saw_done = false;
                    loop {
                        match resp.chunk().await {
                            Ok(Some(bytes)) => {
                                sse_buf.extend_from_slice(&bytes);
                                while let Some(nl) = sse_buf.iter().position(|&b| b == b'\n') {
                                    let line_bytes: Vec<u8> = sse_buf.drain(..=nl).collect();
                                    if process_sse_line(
                                        &line_bytes,
                                        attempt_start,
                                        &mut ttft_ms,
                                        &mut final_usage,
                                        &mut final_content,
                                        &mut final_finish_reason,
                                    ) {
                                        saw_done = true;
                                        break;
                                    }
                                }
                                if saw_done {
                                    break;
                                }
                            }
                            Ok(None) => {
                                if !sse_buf.is_empty() {
                                    let tail: Vec<u8> = sse_buf.drain(..).collect();
                                    let _ = process_sse_line(
                                        &tail,
                                        attempt_start,
                                        &mut ttft_ms,
                                        &mut final_usage,
                                        &mut final_content,
                                        &mut final_finish_reason,
                                    );
                                }
                                break;
                            }
                            Err(e) => {
                                stream_err = Some(SavantError::Http(e));
                                break;
                            }
                        }
                    }

                    if let Some(err) = stream_err {
                        if attempt < backoff_secs.len() {
                            let wait = backoff_secs[attempt];
                            warn!(batch = %dossier.batch_id, pass = %pass_name, wait_secs = wait, error = %err, "SSE stream interrupted; backing off");
                            tokio::time::sleep(Duration::from_secs(wait)).await;
                            last_err = Some(err);
                            continue;
                        }
                        return Err(err);
                    }
                    break;
                }
                Err(e) => {
                    let err = SavantError::Http(e);
                    if attempt < backoff_secs.len() {
                        let wait = backoff_secs[attempt];
                        warn!(batch = %dossier.batch_id, pass = %pass_name, wait_secs = wait, error = %err, "Transient SubQ transport error; backing off");
                        tokio::time::sleep(Duration::from_secs(wait)).await;
                        last_err = Some(err);
                        continue;
                    }
                    return Err(err);
                }
            }
        }

        if let Some(err) = last_err {
            if final_content.is_empty() && final_finish_reason == "unknown" {
                return Err(err);
            }
        }

        let elapsed_ms = start.elapsed().as_millis();
        let telemetry = PassTelemetry {
            batch_id: dossier.batch_id.clone(),
            tier_label: tier_label.to_string(),
            pass_name: pass_name.to_string(),
            model: SAVANT_MODEL.to_string(),
            prompt_tokens: final_usage.prompt_tokens,
            cached_tokens: final_usage.prompt_tokens_details.cached_tokens,
            completion_tokens: final_usage.completion_tokens,
            reasoning_tokens: final_usage.completion_tokens_details.reasoning_tokens,
            ttft_ms: ttft_ms.unwrap_or(elapsed_ms),
            elapsed_ms,
        };

        eprintln!(
            "  [{}] prompt={} cached={} out={} (reason={}) ttft={}ms elapsed={}ms finish={}",
            telemetry.pass_name,
            telemetry.prompt_tokens,
            telemetry.cached_tokens,
            telemetry.completion_tokens,
            telemetry.reasoning_tokens,
            telemetry.ttft_ms,
            telemetry.elapsed_ms,
            final_finish_reason
        );

        info!(
            batch = %dossier.batch_id,
            pass = %telemetry.pass_name,
            prompt_tokens = telemetry.prompt_tokens,
            cached_tokens = telemetry.cached_tokens,
            reasoning_tokens = telemetry.reasoning_tokens,
            completion_tokens = telemetry.completion_tokens,
            ttft_ms = telemetry.ttft_ms,
            elapsed_ms = telemetry.elapsed_ms,
            finish_reason = %final_finish_reason,
            "Savant pass completed"
        );

        if final_finish_reason != "stop" {
            warn!(
                batch = %dossier.batch_id,
                pass = %pass_name,
                finish_reason = %final_finish_reason,
                "Non-stop finish_reason detected"
            );
            return Err(SavantError::TruncatedByReasoning {
                finish_reason: final_finish_reason,
                reasoning_tokens: telemetry.reasoning_tokens,
            });
        }

        if final_content.trim().is_empty() {
            return Err(SavantError::TruncatedByReasoning {
                finish_reason: final_finish_reason,
                reasoning_tokens: telemetry.reasoning_tokens,
            });
        }

        let sanitized = sanitize_json_payload(&final_content);
        let data: T = serde_json::from_str(&sanitized)?;
        Ok((data, telemetry))
    }
}

/// Builds request headers safely without panicking on invalid API key bytes.
fn build_auth_headers(api_key: &str, session_id: Option<&str>) -> Result<HeaderMap, SavantError> {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    let auth_val = HeaderValue::from_str(&format!("Bearer {}", api_key))
        .map_err(|_| SavantError::InvalidApiKey)?;
    headers.insert(AUTHORIZATION, auth_val);
    if let Some(sid) = session_id {
        if let Ok(sess) = HeaderValue::from_str(sid) {
            headers.insert("x-session-id", sess);
        }
    }
    Ok(headers)
}

/// Processes a single SSE line; returns `true` when `[DONE]` sentinel is reached.
fn process_sse_line(
    line_bytes: &[u8],
    attempt_start: Instant,
    ttft_ms: &mut Option<u128>,
    final_usage: &mut Usage,
    final_content: &mut String,
    final_finish_reason: &mut String,
) -> bool {
    let line = String::from_utf8_lossy(line_bytes).trim().to_string();
    if !line.starts_with("data:") {
        return false;
    }
    let data_str = line[5..].trim();
    if data_str == "[DONE]" {
        return true;
    }
    if ttft_ms.is_none() {
        *ttft_ms = Some(attempt_start.elapsed().as_millis());
    }
    if let Ok(chunk) = serde_json::from_str::<StreamChunk>(data_str) {
        if let Some(u) = chunk.usage {
            *final_usage = u;
        }
        for ch in chunk.choices {
            if let Some(c) = ch.delta.content {
                final_content.push_str(&c);
            }
            if let Some(fr) = ch.finish_reason {
                *final_finish_reason = fr;
            }
        }
    }
    false
}

/// Strips optional markdown fences and escapes raw control characters (< 0x20) inside JSON strings.
fn sanitize_json_payload(raw: &str) -> String {
    let trimmed = raw.trim();
    let unfenced = if trimmed.starts_with("```") {
        let mut s = trimmed.trim_start_matches("```json").trim_start_matches("```");
        if let Some(end) = s.rfind("```") {
            s = &s[..end];
        }
        s.trim()
    } else {
        trimmed
    };

    let mut out = String::with_capacity(unfenced.len());
    let mut in_string = false;
    let chars: Vec<char> = unfenced.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if in_string {
            if ch == '\\' {
                if i + 1 < chars.len() {
                    let nxt = chars[i + 1];
                    let valid_unicode = nxt == 'u'
                        && i + 5 < chars.len()
                        && chars[i + 2..=i + 5].iter().all(|c| c.is_ascii_hexdigit());
                    if matches!(nxt, '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') || valid_unicode {
                        out.push('\\');
                        out.push(nxt);
                        i += 2;
                        continue;
                    }
                    // Invalid JSON escape (e.g. \' or \s) -> double the backslash
                    out.push_str("\\\\");
                    i += 1;
                    continue;
                }
                out.push_str("\\\\");
            } else if ch == '"' {
                in_string = false;
                out.push(ch);
            } else if (ch as u32) < 0x20 {
                match ch {
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    _ => out.push(' '),
                }
            } else {
                out.push(ch);
            }
        } else if ch == '"' {
            in_string = true;
            out.push(ch);
        } else if (ch as u32) < 0x20 && ch != '\n' && ch != '\r' && ch != '\t' {
            out.push(' ');
        } else {
            out.push(ch);
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::sanitize_json_payload;

    #[test]
    fn sanitize_handles_fences_controls_and_bad_escapes() {
        let raw = "```json\n{\"quote\": \"a\nb\tc \\'ok\\' \\u0041\"}\n```";
        let clean = sanitize_json_payload(raw);
        let parsed: serde_json::Value = serde_json::from_str(&clean).expect("should parse sanitized JSON");
        assert!(parsed["quote"].as_str().unwrap().contains("ok"));
    }
}

fn schema_pass1_entities() -> Value {
    json!({
        "type": "json_schema",
        "json_schema": {
            "name": "pass1_entity_output",
            "strict": true,
            "schema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["entities", "mentions"],
                "properties": {
                    "entities": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["canonical_name", "entity_type", "aliases"],
                            "properties": {
                                "canonical_name": { "type": "string" },
                                "entity_type": {
                                    "type": "string",
                                    "enum": ["person", "org", "legislation", "think_tank"]
                                },
                                "aliases": {
                                    "type": "array",
                                    "items": { "type": "string" }
                                }
                            }
                        }
                    },
                    "mentions": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["doc_id", "canonical_name", "confidence"],
                            "properties": {
                                "doc_id": { "type": "string" },
                                "canonical_name": { "type": "string" },
                                "confidence": { "type": "number" }
                            }
                        }
                    }
                }
            }
        }
    })
}

fn schema_pass2_framing() -> Value {
    json!({
        "type": "json_schema",
        "json_schema": {
            "name": "pass2_framing_output",
            "strict": true,
            "schema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["frames"],
                "properties": {
                    "frames": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["label", "signature_terms", "first_seen_at", "propagating_doc_ids"],
                            "properties": {
                                "label": { "type": "string" },
                                "signature_terms": {
                                    "type": "array",
                                    "items": { "type": "string" }
                                },
                                "first_seen_at": {
                                    "type": "string",
                                    "description": "ISO-8601 / RFC3339 UTC timestamp"
                                },
                                "propagating_doc_ids": {
                                    "type": "array",
                                    "items": { "type": "string" }
                                }
                            }
                        }
                    }
                }
            }
        }
    })
}

fn schema_pass3_omissions() -> Value {
    json!({
        "type": "json_schema",
        "json_schema": {
            "name": "pass3_omission_output",
            "strict": true,
            "schema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["omissions"],
                "properties": {
                    "omissions": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["outlet_doc_id", "primary_source_doc_id", "omitted_fact", "primary_quote"],
                            "properties": {
                                "outlet_doc_id": { "type": "string" },
                                "primary_source_doc_id": { "type": "string" },
                                "omitted_fact": { "type": "string" },
                                "primary_quote": { "type": "string" }
                            }
                        }
                    }
                }
            }
        }
    })
}
