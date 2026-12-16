use chrono::Utc;
use lacuna_engine::batcher::SmartBatcher;
use lacuna_engine::firewall::CitationFirewall;
use surrealdb::engine::any;

#[tokio::test]
async fn awareness_schema_bm25_hybrid_and_weighted_omissions_work_on_4_1() {
    let db = any::connect("mem://").await.expect("mem:// connect failed");
    db.use_ns("test_ns")
        .use_db("lacuna_41")
        .await
        .expect("use_ns/use_db failed");

    let schema_sql = include_str!("../schema/awareness.surql");
    db.query(schema_sql)
        .await
        .expect("awareness.surql exec failed")
        .check()
        .expect("awareness.surql check failed");

    let unit_vec: Vec<f32> = (0..768).map(|i| if i == 0 { 1.0 } else { 0.0 }).collect();
    let alt_vec: Vec<f32> = (0..768).map(|i| if i == 1 { 1.0 } else { 0.0 }).collect();
    let now = Utc::now().to_rfc3339();

    let seed_sql = "
        CREATE document:doc_a SET
            doc_id = 'doc:a', source = 'outlet_alpha', published_at = type::datetime($now),
            content_hash = 'ha', body = 'Central bank liquidity disclosure omitted maturity mismatch.',
            token_count = 120, embedding = $unit_vec, synth_status = 'pending';
        CREATE document:doc_b SET
            doc_id = 'doc:b', source = 'regulator_mid', published_at = type::datetime($now),
            content_hash = 'hb', body = 'Supervisory exam flagged held-to-maturity bond duration risk.',
            token_count = 140, embedding = $unit_vec, synth_status = 'pending';
        CREATE document:doc_c SET
            doc_id = 'doc:c', source = 'primary_filing', published_at = type::datetime($now),
            content_hash = 'hc', body = 'Form 10-K Note 4 reports $15.1B unrealized HTM losses.',
            token_count = 160, embedding = $alt_vec, synth_status = 'pending';
        CREATE document:doc_weak SET
            doc_id = 'doc:weak', source = 'rumor_blog', published_at = type::datetime($now),
            content_hash = 'hd', body = 'Unverified rumor.',
            token_count = 40, embedding = $alt_vec, synth_status = 'pending';

        RELATE document:doc_a->omits_fact->document:doc_b SET
            fact_key = 'k1', omitted_fact = 'maturity mismatch', primary_quote = 'duration risk',
            confidence = 0.95, batch_id = 'b1', model = 'test';
        RELATE document:doc_b->omits_fact->document:doc_c SET
            fact_key = 'k2', omitted_fact = 'htm losses', primary_quote = '$15.1B unrealized',
            confidence = 0.90, batch_id = 'b1', model = 'test';
        -- Cycle back to doc_a to test +acyclic termination
        RELATE document:doc_c->omits_fact->document:doc_a SET
            fact_key = 'k3', omitted_fact = 'cycle', primary_quote = 'liquidity disclosure',
            confidence = 0.90, batch_id = 'b1', model = 'test';
        -- Low-confidence edge exceeds budget = 1.0 (-ln(0.1) = 2.30)
        RELATE document:doc_a->omits_fact->document:doc_weak SET
            fact_key = 'k4', omitted_fact = 'weak link', primary_quote = 'Unverified',
            confidence = 0.10, batch_id = 'b1', model = 'test';
    ";

    db.query(seed_sql)
        .bind(("now", now))
        .bind(("unit_vec", unit_vec.clone()))
        .bind(("alt_vec", alt_vec))
        .await
        .expect("seed failed")
        .check()
        .expect("seed check failed");

    // 1. Weighted +budget +acyclic omission traversal
    let firewall = CitationFirewall::new(db.clone(), "test-4.1");
    let chain = firewall
        .trace_weighted_omissions("doc:a", 1.0)
        .await
        .expect("trace_weighted_omissions failed");
    assert!(chain.contains(&"doc:b".to_string()), "expected doc:b in {chain:?}");
    assert!(chain.contains(&"doc:c".to_string()), "expected doc:c in {chain:?}");
    assert!(!chain.contains(&"doc:weak".to_string()), "weak edge should exceed budget: {chain:?}");

    // 2. Hybrid BM25 + QUANTIZER BINARY HNSW dossier builder via search::rrf()
    let batcher = SmartBatcher::new(db, 10_000, 10, 32);
    let dossier = batcher
        .build_hybrid_dossier("liquidity mismatch duration", unit_vec, 30)
        .await
        .expect("build_hybrid_dossier failed");
    assert!(!dossier.valid_doc_ids.is_empty());
    assert!(dossier.valid_doc_ids.contains("doc:a"));
}
