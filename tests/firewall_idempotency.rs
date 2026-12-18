use chrono::{DateTime, Utc};
use lacuna_engine::firewall::CitationFirewall;
use lacuna_engine::models::{
    ExtractedEntity, ExtractedFrame, ExtractedMention, ExtractedOmission, LockedDossier,
    Pass1EntityOutput, Pass2FramingOutput, Pass3OmissionOutput,
};
use std::collections::{HashMap, HashSet};
use surrealdb::engine::any;
use surrealdb::types::SurrealValue;
use surrealdb::Surreal;

#[derive(Debug, SurrealValue)]
struct CountRow {
    total: i64,
}

#[derive(Debug, SurrealValue)]
struct MentionCheck {
    doc_id: String,
    confidence: f64,
    model: String,
}

#[derive(Debug, SurrealValue)]
struct EntityCheck {
    aliases: Vec<String>,
}

#[derive(Debug, SurrealValue)]
struct OmissionCheck {
    omitted_fact: String,
    primary_quote: String,
    model: String,
}

const SCHEMA_SQL: &str = "
    DEFINE TABLE document SCHEMAFULL;
    DEFINE FIELD doc_id       ON document TYPE string;
    DEFINE FIELD source       ON document TYPE string;
    DEFINE FIELD published_at ON document TYPE datetime;
    DEFINE FIELD content_hash ON document TYPE string;
    DEFINE FIELD body         ON document TYPE string;
    DEFINE FIELD token_count  ON document TYPE int;
    DEFINE FIELD synth_status ON document TYPE string DEFAULT 'pending';

    DEFINE TABLE synthesis_batch SCHEMAFULL;
    DEFINE FIELD batch_id     ON synthesis_batch TYPE string;
    DEFINE FIELD status       ON synthesis_batch TYPE string;

    DEFINE TABLE entity SCHEMAFULL;
    DEFINE FIELD canonical_name ON entity TYPE string;
    DEFINE FIELD entity_type    ON entity TYPE string;
    DEFINE FIELD aliases        ON entity TYPE array<string> DEFAULT [];

    DEFINE TABLE frame_pattern SCHEMAFULL;
    DEFINE FIELD label           ON frame_pattern TYPE string;
    DEFINE FIELD signature_terms ON frame_pattern TYPE array<string>;
    DEFINE FIELD first_seen_at   ON frame_pattern TYPE datetime;
    DEFINE FIELD batch_id        ON frame_pattern TYPE string;

    DEFINE TABLE mentions SCHEMAFULL TYPE RELATION IN document OUT entity;
    DEFINE FIELD confidence ON mentions TYPE float;
    DEFINE FIELD batch_id   ON mentions TYPE string;
    DEFINE FIELD model      ON mentions TYPE string;
    DEFINE FIELD updated_at ON mentions TYPE datetime DEFAULT time::now();
    DEFINE INDEX idx_mentions_unique ON TABLE mentions FIELDS in, out UNIQUE;

    DEFINE TABLE propagates_frame SCHEMAFULL TYPE RELATION IN document OUT frame_pattern;
    DEFINE FIELD batch_id   ON propagates_frame TYPE string;
    DEFINE FIELD model      ON propagates_frame TYPE string;
    DEFINE FIELD updated_at ON propagates_frame TYPE datetime DEFAULT time::now();
    DEFINE INDEX idx_propagates_frame_unique ON TABLE propagates_frame FIELDS in, out UNIQUE;

    DEFINE TABLE omits_fact SCHEMAFULL TYPE RELATION IN document OUT document;
    DEFINE FIELD fact_key      ON omits_fact TYPE string;
    DEFINE FIELD omitted_fact  ON omits_fact TYPE string;
    DEFINE FIELD primary_quote ON omits_fact TYPE string;
    DEFINE FIELD batch_id      ON omits_fact TYPE string;
    DEFINE FIELD model         ON omits_fact TYPE string;
    DEFINE FIELD updated_at    ON omits_fact TYPE datetime DEFAULT time::now();
    DEFINE INDEX idx_omits_fact_unique ON TABLE omits_fact FIELDS in, out, fact_key UNIQUE;
";

async fn count_rows(db: &Surreal<any::Any>, table: &str) -> i64 {
    let mut res = db
        .query("SELECT count() AS total FROM type::table($tbl) GROUP ALL;")
        .bind(("tbl", table.to_string()))
        .await
        .expect("count query failed");
    let rows: Vec<CountRow> = res.take(0).expect("take count failed");
    rows.first().map(|r| r.total).unwrap_or(0)
}

#[tokio::test]
async fn firewall_rejects_hallucinations_and_updates_edges_idempotently() {
    let db = any::connect("mem://").await.expect("mem:// connect failed");
    db.use_ns("test_ns")
        .use_db("test_awareness")
        .await
        .expect("use_ns/use_db failed");

    db.query(SCHEMA_SQL)
        .await
        .expect("schema exec failed")
        .check()
        .expect("schema check failed");

    let seed_sql = "
        CREATE document:primary_01 SET
            doc_id = 'doc:primary_01', source = 'official_gazette',
            published_at = d'2026-12-10T08:00:00Z', content_hash = 'h1',
            body = 'Primary statutory text.', token_count = 500, synth_status = 'batched';
        CREATE document:outlet_a SET
            doc_id = 'doc:outlet_a', source = 'outlet_alpha',
            published_at = d'2026-12-11T09:00:00Z', content_hash = 'h2',
            body = 'Outlet A coverage.', token_count = 400, synth_status = 'batched';
        CREATE document:outlet_b SET
            doc_id = 'doc:outlet_b', source = 'outlet_beta',
            published_at = d'2026-12-11T10:30:00Z', content_hash = 'h3',
            body = 'Outlet B coverage.', token_count = 420, synth_status = 'batched';
        CREATE synthesis_batch:batch_test_01 SET
            batch_id = 'batch_test_01', status = 'locked';
    ";
    db.query(seed_sql)
        .await
        .expect("seed failed")
        .check()
        .expect("seed check failed");

    let valid_doc_ids: HashSet<String> = [
        "doc:primary_01".to_string(),
        "doc:outlet_a".to_string(),
        "doc:outlet_b".to_string(),
    ]
    .into_iter()
    .collect();

    let doc_bodies = HashMap::from([
        (
            "doc:primary_01".to_string(),
            "Primary statutory text. Article 14: expires Dec 2028. Article 14(2): full sunset on 31 Dec 2028. Annex II excludes sovereign bonds.".to_string(),
        ),
        ("doc:outlet_a".to_string(), "Outlet A coverage.".to_string()),
        ("doc:outlet_b".to_string(), "Outlet B coverage.".to_string()),
    ]);

    let dossier = LockedDossier {
        batch_id: "batch_test_01".to_string(),
        total_tokens: 1_320,
        serialized_prefix: String::new(),
        valid_doc_ids,
        doc_bodies,
        doc_dates: HashMap::new(),
    };

    let first_seen: DateTime<Utc> = DateTime::parse_from_rfc3339("2026-12-11T09:00:00Z")
        .unwrap()
        .with_timezone(&Utc);

    // RUN 1: Mix of valid citations + hallucinated IDs + self-referential omission
    let firewall_v1 = CitationFirewall::new(db.clone(), "subq-savant-1.4-run1");
    let report1 = firewall_v1
        .verify_and_commit(
            &dossier,
            Pass1EntityOutput {
                entities: vec![ExtractedEntity {
                    canonical_name: "European Commission".into(),
                    entity_type: "org".into(),
                    aliases: vec!["EC".into()],
                }],
                mentions: vec![
                    ExtractedMention {
                        doc_id: "doc:outlet_a".into(),
                        canonical_name: "European Commission".into(),
                        confidence: 0.72,
                    },
                    ExtractedMention {
                        doc_id: "doc:outlet_b".into(),
                        canonical_name: "European Commission".into(),
                        confidence: 0.95,
                    },
                    ExtractedMention {
                        doc_id: "doc:hallucinated_999".into(),
                        canonical_name: "European Commission".into(),
                        confidence: 0.99,
                    },
                ],
            },
            Pass2FramingOutput {
                frames: vec![ExtractedFrame {
                    label: "Strategic Autonomy Push".into(),
                    signature_terms: vec!["strategic autonomy".into()],
                    first_seen_at: first_seen,
                    propagating_doc_ids: vec![
                        "doc:outlet_a".into(),
                        "doc:ghost_404".into(),
                    ],
                }],
            },
            Pass3OmissionOutput {
                omissions: vec![
                    ExtractedOmission {
                        outlet_doc_id: "doc:outlet_a".into(),
                        primary_source_doc_id: "doc:primary_01".into(),
                        omitted_fact: "Sunset clause expires in 2028".into(),
                        primary_quote: "Article 14: expires Dec 2028.".into(),
                        ..Default::default()
                    },
                    ExtractedOmission {
                        outlet_doc_id: "doc:outlet_a".into(),
                        primary_source_doc_id: "doc:nonexistent_filing".into(),
                        omitted_fact: "Invented clause".into(),
                        primary_quote: "N/A".into(),
                        ..Default::default()
                    },
                    ExtractedOmission {
                        outlet_doc_id: "doc:outlet_a".into(),
                        primary_source_doc_id: "doc:outlet_a".into(),
                        omitted_fact: "Self loop".into(),
                        primary_quote: "N/A".into(),
                        ..Default::default()
                    },
                    ExtractedOmission {
                        outlet_doc_id: "doc:outlet_a".into(),
                        primary_source_doc_id: "doc:primary_01".into(),
                        omitted_fact: "Valid DOC_IDs but fabricated quote".into(),
                        primary_quote: "This sentence never appears anywhere in the primary filing.".into(),
                        ..Default::default()
                    },
                ],
            },
        )
        .await
        .expect("Run 1 commit failed");

    assert_eq!(report1.accepted_entities, 1);
    assert_eq!(report1.accepted_mentions, 2);
    assert_eq!(report1.rejected_mentions, 1);
    assert_eq!(report1.accepted_frames, 1);
    assert_eq!(report1.rejected_frame_edges, 1);
    assert_eq!(report1.accepted_omissions, 1);
    assert_eq!(report1.rejected_omissions, 3);
    assert_eq!(report1.rejected_unverified_quotes, 1);

    // Ensure validated accepted_pass* mirrors Firewall acceptance and drops fabricated quotes/ghost IDs
    let mem_validated = lacuna_engine::firewall::validate_against_manifest(
        &dossier,
        Pass1EntityOutput {
            entities: vec![ExtractedEntity {
                canonical_name: "European Commission".into(),
                entity_type: "org".into(),
                aliases: vec!["EC".into()],
            }],
            mentions: vec![
                ExtractedMention { doc_id: "doc:outlet_a".into(), canonical_name: "European Commission".into(), confidence: 0.9 },
                ExtractedMention { doc_id: "doc:hallucinated_999".into(), canonical_name: "European Commission".into(), confidence: 0.9 },
            ],
        },
        Pass2FramingOutput {
            frames: vec![ExtractedFrame {
                label: "Strategic Autonomy Push".into(),
                signature_terms: vec!["strategic autonomy".into()],
                first_seen_at: first_seen,
                propagating_doc_ids: vec!["doc:outlet_a".into(), "doc:ghost_404".into()],
            }],
        },
        Pass3OmissionOutput {
            omissions: vec![
                ExtractedOmission {
                    outlet_doc_id: "doc:outlet_a".into(),
                    primary_source_doc_id: "doc:primary_01".into(),
                    omitted_fact: "Sunset clause expires in 2028".into(),
                    primary_quote: "Article 14: expires Dec 2028.".into(),
                    ..Default::default()
                },
                ExtractedOmission {
                    outlet_doc_id: "doc:outlet_a".into(),
                    primary_source_doc_id: "doc:primary_01".into(),
                    omitted_fact: "Valid DOC_IDs but fabricated quote".into(),
                    primary_quote: "This sentence never appears anywhere in the primary filing.".into(),
                    ..Default::default()
                },
            ],
        },
    );
    assert_eq!(mem_validated.accepted_pass1.mentions.len(), mem_validated.report.accepted_mentions);
    assert_eq!(mem_validated.accepted_pass2.frames.len(), mem_validated.report.accepted_frames);
    assert_eq!(mem_validated.accepted_pass2.frames[0].propagating_doc_ids, vec!["doc:outlet_a"]);
    assert_eq!(mem_validated.accepted_pass3.omissions.len(), mem_validated.report.accepted_omissions);
    assert_eq!(mem_validated.accepted_pass3.omissions.len(), 1);
    assert_eq!(mem_validated.accepted_pass3.omissions[0].omitted_fact, "Sunset clause expires in 2028");
    assert_eq!(mem_validated.report.omission_candidates_total, 2);
    assert_eq!(mem_validated.report.verified_exact, 1);
    assert_eq!(mem_validated.report.rejected_audit_log.len(), 3);

    // RUN 2: Re-run the same LockedDossier with updated values + a 2nd distinct omission
    let firewall_v2 = CitationFirewall::new(db.clone(), "subq-savant-1.4-run2");
    let report2 = firewall_v2
        .verify_and_commit(
            &dossier,
            Pass1EntityOutput {
                entities: vec![ExtractedEntity {
                    canonical_name: "European Commission".into(),
                    entity_type: "org".into(),
                    aliases: vec!["EC".into(), "Brussels Executive".into()],
                }],
                mentions: vec![
                    ExtractedMention {
                        doc_id: "doc:outlet_a".into(),
                        canonical_name: "European Commission".into(),
                        confidence: 0.94,
                    },
                    ExtractedMention {
                        doc_id: "doc:outlet_b".into(),
                        canonical_name: "European Commission".into(),
                        confidence: 0.60,
                    },
                ],
            },
            Pass2FramingOutput {
                frames: vec![ExtractedFrame {
                    label: "Strategic Autonomy Push".into(),
                    signature_terms: vec!["strategic autonomy".into(), "sovereign stack".into()],
                    first_seen_at: first_seen,
                    propagating_doc_ids: vec!["doc:outlet_a".into(), "doc:outlet_b".into()],
                }],
            },
            Pass3OmissionOutput {
                omissions: vec![
                    ExtractedOmission {
                        outlet_doc_id: "doc:outlet_a".into(),
                        primary_source_doc_id: "doc:primary_01".into(),
                        omitted_fact: "Sunset clause expires in 2028".into(),
                        primary_quote: "Article 14(2): full sunset on 31 Dec 2028.".into(),
                        ..Default::default()
                    },
                    ExtractedOmission {
                        outlet_doc_id: "doc:outlet_a".into(),
                        primary_source_doc_id: "doc:primary_01".into(),
                        omitted_fact: "Exemption for sovereign debt issuers".into(),
                        primary_quote: "Annex II excludes sovereign bonds.".into(),
                        ..Default::default()
                    },
                ],
            },
        )
        .await
        .expect("Run 2 commit failed");

    assert_eq!(report2.rejected_mentions, 0);
    assert_eq!(report2.rejected_omissions, 0);

    // Verify exact edge counts (zero duplicates across re-runs)
    assert_eq!(count_rows(&db, "entity").await, 1);
    assert_eq!(count_rows(&db, "mentions").await, 2);
    assert_eq!(count_rows(&db, "frame_pattern").await, 1);
    assert_eq!(count_rows(&db, "propagates_frame").await, 2);
    assert_eq!(count_rows(&db, "omits_fact").await, 2);

    // Verify entity alias deduplication
    let mut ent_res = db
        .query("SELECT aliases FROM entity:european_commission;")
        .await
        .unwrap();
    let ents: Vec<EntityCheck> = ent_res.take(0).unwrap();
    assert_eq!(ents[0].aliases.len(), 2);
    assert!(ents[0].aliases.contains(&"EC".to_string()));
    assert!(ents[0].aliases.contains(&"Brussels Executive".to_string()));

    // Verify math::max confidence merge on mentions
    let mut m_res = db
        .query("SELECT in.doc_id AS doc_id, confidence, model FROM mentions ORDER BY doc_id ASC;")
        .await
        .unwrap();
    let mentions: Vec<MentionCheck> = m_res.take(0).unwrap();
    assert_eq!(mentions[0].doc_id, "doc:outlet_a");
    assert!((mentions[0].confidence - 0.94).abs() < 1e-4);
    assert_eq!(mentions[0].model, "subq-savant-1.4-run2");

    assert_eq!(mentions[1].doc_id, "doc:outlet_b");
    assert!((mentions[1].confidence - 0.95).abs() < 1e-4);
    assert_eq!(mentions[1].model, "subq-savant-1.4-run2");

    // Verify omits_fact updated omission #1 in place and preserved omission #2
    let mut o_res = db
        .query("SELECT omitted_fact, primary_quote, model FROM omits_fact ORDER BY omitted_fact ASC;")
        .await
        .unwrap();
    let omissions: Vec<OmissionCheck> = o_res.take(0).unwrap();
    assert_eq!(omissions[0].omitted_fact, "Exemption for sovereign debt issuers");
    assert_eq!(omissions[1].omitted_fact, "Sunset clause expires in 2028");
    assert_eq!(
        omissions[1].primary_quote,
        "Article 14(2): full sunset on 31 Dec 2028."
    );
    assert_eq!(omissions[1].model, "subq-savant-1.4-run2");
}
