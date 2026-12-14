use crate::models::{
    ExtractedEntity, ExtractedFrame, ExtractedMention, ExtractedOmission, FirewallReport,
    LockedDossier, Pass1EntityOutput, Pass2FramingOutput, Pass3OmissionOutput,
};
use serde::Serialize;
use surrealdb::engine::any::Any;
use surrealdb::types::SurrealValue;
use surrealdb::Surreal;
use thiserror::Error;
use tracing::warn;

#[derive(Debug, Error)]
pub enum FirewallError {
    #[error("SurrealDB transaction error: {0}")]
    Db(#[from] surrealdb::Error),
}

#[derive(SurrealValue, Serialize)]
pub struct VerifiedEntity {
    pub slug: String,
    pub canonical_name: String,
    pub entity_type: String,
    pub aliases: Vec<String>,
}

#[derive(SurrealValue, Serialize)]
pub struct VerifiedMention {
    pub doc_id: String,
    pub entity_slug: String,
    pub confidence: f32,
}

#[derive(SurrealValue, Serialize)]
pub struct VerifiedFrame {
    pub slug: String,
    pub label: String,
    pub signature_terms: Vec<String>,
    pub first_seen_at: chrono::DateTime<chrono::Utc>,
    pub doc_ids: Vec<String>,
}

#[derive(SurrealValue, Serialize)]
pub struct VerifiedOmission {
    pub outlet_doc_id: String,
    pub primary_doc_id: String,
    pub fact_key: String,
    pub omitted_fact: String,
    pub primary_quote: String,
}

pub struct ValidatedBundle {
    pub report: FirewallReport,
    pub entities: Vec<VerifiedEntity>,
    pub mentions: Vec<VerifiedMention>,
    pub frames: Vec<VerifiedFrame>,
    pub omissions: Vec<VerifiedOmission>,
    pub accepted_pass1: Pass1EntityOutput,
    pub accepted_pass2: Pass2FramingOutput,
    pub accepted_pass3: Pass3OmissionOutput,
}

/// Validates all 3 Savant passes in memory against the locked dossier manifest.
pub fn validate_against_manifest(
    dossier: &LockedDossier,
    pass1: Pass1EntityOutput,
    pass2: Pass2FramingOutput,
    pass3: Pass3OmissionOutput,
) -> ValidatedBundle {
    let mut report = FirewallReport {
        batch_id: dossier.batch_id.clone(),
        ..Default::default()
    };

    let mut accepted_raw_entities: Vec<ExtractedEntity> = Vec::new();
    let mut entities = Vec::new();
    for e in pass1.entities {
        if !e.canonical_name.trim().is_empty() {
            entities.push(VerifiedEntity {
                slug: slugify(&e.canonical_name),
                canonical_name: e.canonical_name.clone(),
                entity_type: e.entity_type.clone(),
                aliases: e.aliases.clone(),
            });
            accepted_raw_entities.push(e);
        }
    }
    report.accepted_entities = entities.len();

    let mut accepted_raw_mentions: Vec<ExtractedMention> = Vec::new();
    let mut mentions = Vec::new();
    for mut m in pass1.mentions {
        if dossier.valid_doc_ids.contains(&m.doc_id) {
            m.confidence = m.confidence.clamp(0.0, 1.0);
            mentions.push(VerifiedMention {
                doc_id: m.doc_id.clone(),
                entity_slug: slugify(&m.canonical_name),
                confidence: m.confidence,
            });
            accepted_raw_mentions.push(m);
        } else {
            report.rejected_mentions += 1;
            warn!(batch = %dossier.batch_id, doc_id = %m.doc_id, "Dropped hallucinated mention doc_id");
        }
    }
    report.accepted_mentions = mentions.len();

    let mut accepted_raw_frames: Vec<ExtractedFrame> = Vec::new();
    let mut frames = Vec::new();
    for mut f in pass2.frames {
        let mut valid_docs = Vec::new();
        for doc_id in f.propagating_doc_ids {
            if dossier.valid_doc_ids.contains(&doc_id) {
                valid_docs.push(doc_id);
            } else {
                report.rejected_frame_edges += 1;
            }
        }
        if !valid_docs.is_empty() {
            f.propagating_doc_ids = valid_docs.clone();
            frames.push(VerifiedFrame {
                slug: slugify(&format!("{}_{}", dossier.batch_id, f.label)),
                label: f.label.clone(),
                signature_terms: f.signature_terms.clone(),
                first_seen_at: f.first_seen_at,
                doc_ids: valid_docs,
            });
            accepted_raw_frames.push(f);
        }
    }
    report.accepted_frames = frames.len();

    let mut accepted_raw_omissions: Vec<ExtractedOmission> = Vec::new();
    let mut omissions = Vec::new();
    for o in pass3.omissions {
        let outlet_ok = dossier.valid_doc_ids.contains(&o.outlet_doc_id);
        let primary_ok = dossier.valid_doc_ids.contains(&o.primary_source_doc_id);
        if !(outlet_ok && primary_ok && o.outlet_doc_id != o.primary_source_doc_id) {
            report.rejected_omissions += 1;
            warn!(
                batch = %dossier.batch_id,
                outlet = %o.outlet_doc_id,
                primary = %o.primary_source_doc_id,
                "Dropped unverified omission edge"
            );
            continue;
        }
        // Quote verification: if the dossier holds the cited primary text, verify primary_quote actually appears inside it.
        if let Some(primary_body) = dossier.doc_bodies.get(&o.primary_source_doc_id) {
            if !verify_quote_in_body(&o.primary_quote, primary_body) {
                report.rejected_omissions += 1;
                report.rejected_unverified_quotes += 1;
                warn!(
                    batch = %dossier.batch_id,
                    primary = %o.primary_source_doc_id,
                    quote = %o.primary_quote,
                    "Dropped omission whose primary_quote could not be verified in the cited document"
                );
                continue;
            }
        }
        let mut fk = slugify(&o.omitted_fact);
        fk.truncate(64);
        omissions.push(VerifiedOmission {
            outlet_doc_id: o.outlet_doc_id.clone(),
            primary_doc_id: o.primary_source_doc_id.clone(),
            fact_key: fk,
            omitted_fact: o.omitted_fact.clone(),
            primary_quote: o.primary_quote.clone(),
        });
        accepted_raw_omissions.push(o);
    }
    report.accepted_omissions = omissions.len();

    ValidatedBundle {
        report,
        entities,
        mentions,
        frames,
        omissions,
        accepted_pass1: Pass1EntityOutput {
            entities: accepted_raw_entities,
            mentions: accepted_raw_mentions,
        },
        accepted_pass2: Pass2FramingOutput {
            frames: accepted_raw_frames,
        },
        accepted_pass3: Pass3OmissionOutput {
            omissions: accepted_raw_omissions,
        },
    }
}

pub struct CitationFirewall {
    db: Surreal<Any>,
    model_tag: String,
}

impl CitationFirewall {
    pub fn new(db: Surreal<Any>, model_tag: impl Into<String>) -> Self {
        Self {
            db,
            model_tag: model_tag.into(),
        }
    }

    /// Validates all 3 Savant passes against the locked manifest and commits atomically.
    pub async fn verify_and_commit(
        &self,
        dossier: &LockedDossier,
        pass1: Pass1EntityOutput,
        pass2: Pass2FramingOutput,
        pass3: Pass3OmissionOutput,
    ) -> Result<FirewallReport, FirewallError> {
        let ValidatedBundle {
            report,
            entities,
            mentions,
            frames,
            omissions,
            ..
        } = validate_against_manifest(dossier, pass1, pass2, pass3);

        // 4. Atomic, Idempotent Graph Writeback using composite UNIQUE indexes
        let commit_sql = "
            BEGIN TRANSACTION;

            FOR $e IN $entities {
                UPSERT type::record('entity', $e.slug) SET
                    canonical_name = $e.canonical_name,
                    entity_type    = $e.entity_type,
                    aliases        = array::distinct(array::concat(aliases ?? [], $e.aliases))
                RETURN NONE;
            };

            FOR $m IN $mentions {
                LET $doc = (SELECT VALUE id FROM document WHERE doc_id = $m.doc_id LIMIT 1)[0];
                IF $doc != NONE {
                    INSERT RELATION INTO mentions {
                        in:         $doc,
                        out:        type::record('entity', $m.entity_slug),
                        confidence: $m.confidence,
                        batch_id:   $batch_id,
                        model:      $model_tag,
                        updated_at: time::now()
                    }
                    ON DUPLICATE KEY UPDATE
                        confidence = math::max([confidence, $input.confidence]),
                        batch_id   = $input.batch_id,
                        model      = $input.model,
                        updated_at = time::now()
                    RETURN NONE;
                };
            };

            FOR $f IN $frames {
                LET $frame_id = type::record('frame_pattern', $f.slug);
                UPSERT $frame_id SET
                    label           = $f.label,
                    signature_terms = $f.signature_terms,
                    first_seen_at   = $f.first_seen_at,
                    batch_id        = $batch_id
                RETURN NONE;

                FOR $d_id IN $f.doc_ids {
                    LET $doc = (SELECT VALUE id FROM document WHERE doc_id = $d_id LIMIT 1)[0];
                    IF $doc != NONE {
                        INSERT RELATION INTO propagates_frame {
                            in:         $doc,
                            out:        $frame_id,
                            batch_id:   $batch_id,
                            model:      $model_tag,
                            updated_at: time::now()
                        }
                        ON DUPLICATE KEY UPDATE
                            batch_id   = $input.batch_id,
                            model      = $input.model,
                            updated_at = time::now()
                        RETURN NONE;
                    };
                };
            };

            FOR $o IN $omissions {
                LET $outlet  = (SELECT VALUE id FROM document WHERE doc_id = $o.outlet_doc_id LIMIT 1)[0];
                LET $primary = (SELECT VALUE id FROM document WHERE doc_id = $o.primary_doc_id LIMIT 1)[0];
                IF $outlet != NONE AND $primary != NONE {
                    INSERT RELATION INTO omits_fact {
                        in:            $outlet,
                        out:           $primary,
                        fact_key:      $o.fact_key,
                        omitted_fact:  $o.omitted_fact,
                        primary_quote: $o.primary_quote,
                        batch_id:      $batch_id,
                        model:         $model_tag,
                        updated_at:    time::now()
                    }
                    ON DUPLICATE KEY UPDATE
                        omitted_fact  = $input.omitted_fact,
                        primary_quote = $input.primary_quote,
                        batch_id      = $input.batch_id,
                        model         = $input.model,
                        updated_at    = time::now()
                    RETURN NONE;
                };
            };

            UPDATE document SET synth_status = 'synthesized' WHERE doc_id IN $valid_ids RETURN NONE;
            UPDATE type::record('synthesis_batch', $batch_id) SET status = 'synthesized' RETURN NONE;

            COMMIT TRANSACTION;
        ";

        let valid_ids: Vec<String> = dossier.valid_doc_ids.iter().cloned().collect();

        self.db
            .query(commit_sql)
            .bind(("entities", entities))
            .bind(("mentions", mentions))
            .bind(("frames", frames))
            .bind(("omissions", omissions))
            .bind(("valid_ids", valid_ids))
            .bind(("batch_id", dossier.batch_id.clone()))
            .bind(("model_tag", self.model_tag.clone()))
            .await?
            .check()?;

        Ok(report)
    }
}

/// Deterministic ASCII slugifier for idempotent entity and frame record keys.
pub fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_underscore = false;
    for ch in input.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    out.trim_end_matches('_').to_string()
}

fn normalize_for_quote(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_space = true;
    for ch in input.chars() {
        let mapped = match ch {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            '\u{00a0}' => ' ',
            _ => ch,
        };
        for lc in mapped.to_lowercase() {
            if lc.is_alphanumeric() || lc == '\'' {
                out.push(lc);
                last_space = false;
            } else if !last_space {
                out.push(' ');
                last_space = true;
            }
        }
    }
    out.trim().to_string()
}

/// Checks deterministically whether `quote` appears verbatim (normalized) or with >=85% 4-gram word overlap in `body`.
pub fn verify_quote_in_body(quote: &str, body: &str) -> bool {
    let q = normalize_for_quote(quote);
    if q.is_empty() {
        return false;
    }
    let b = normalize_for_quote(body);
    if b.contains(&q) {
        return true;
    }
    let qw: Vec<&str> = q.split_whitespace().collect();
    if qw.len() < 4 {
        return false;
    }
    let bw: Vec<&str> = b.split_whitespace().collect();
    if bw.len() < 4 {
        return false;
    }
    let b_grams: std::collections::HashSet<[&str; 4]> =
        bw.windows(4).map(|w| [w[0], w[1], w[2], w[3]]).collect();
    let total = qw.windows(4).len();
    let hits = qw
        .windows(4)
        .filter(|w| b_grams.contains(&[w[0], w[1], w[2], w[3]]))
        .count();
    (hits as f64) / (total as f64) >= 0.85
}
