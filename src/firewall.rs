use crate::models::{
    ExtractedEntity, ExtractedFrame, ExtractedMention, ExtractedOmission, FirewallReport,
    LockedDossier, Pass1EntityOutput, Pass2FramingOutput, Pass3OmissionOutput, RejectedAuditEntry,
    VerificationTier,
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
            report.rejected_audit_log.push(RejectedAuditEntry {
                kind: "mention".to_string(),
                doc_id: m.doc_id.clone(),
                secondary_doc_id: None,
                claim: m.canonical_name.clone(),
                quote: None,
                reason: "DOC_ID not present in locked BatchManifest".to_string(),
            });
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
                report.rejected_audit_log.push(RejectedAuditEntry {
                    kind: "frame_edge".to_string(),
                    doc_id,
                    secondary_doc_id: None,
                    claim: f.label.clone(),
                    quote: None,
                    reason: "Frame doc_id not present in locked BatchManifest".to_string(),
                });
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
    report.omission_candidates_total = pass3.omissions.len();
    for mut o in pass3.omissions {
        let outlet_ok = dossier.valid_doc_ids.contains(&o.outlet_doc_id);
        let primary_ok = dossier.valid_doc_ids.contains(&o.primary_source_doc_id);
        if !(outlet_ok && primary_ok && o.outlet_doc_id != o.primary_source_doc_id) {
            report.rejected_omissions += 1;
            let reason = if o.outlet_doc_id == o.primary_source_doc_id {
                "Self-referential omission edge (outlet_doc_id == primary_source_doc_id)".to_string()
            } else {
                format!(
                    "Missing DOC_ID in BatchManifest (outlet_ok={}, primary_ok={})",
                    outlet_ok, primary_ok
                )
            };
            report.rejected_audit_log.push(RejectedAuditEntry {
                kind: "omission_id".to_string(),
                doc_id: o.primary_source_doc_id.clone(),
                secondary_doc_id: Some(o.outlet_doc_id.clone()),
                claim: o.omitted_fact.clone(),
                quote: Some(o.primary_quote.clone()),
                reason,
            });
            warn!(
                batch = %dossier.batch_id,
                outlet = %o.outlet_doc_id,
                primary = %o.primary_source_doc_id,
                "Dropped unverified omission edge"
            );
            continue;
        }
        // 3-tier deterministic quote verification against the locked primary source body.
        if let Some(primary_body) = dossier.doc_bodies.get(&o.primary_source_doc_id) {
            let check = verify_quote_detailed(&o.primary_quote, primary_body);
            match check.tier {
                VerificationTier::Exact => {
                    report.verified_exact += 1;
                    o.verification_tier = Some(VerificationTier::Exact);
                    o.context_before = check.context_before;
                    o.context_after = check.context_after;
                }
                VerificationTier::NormalizedExact => {
                    report.verified_normalized += 1;
                    o.verification_tier = Some(VerificationTier::NormalizedExact);
                    o.context_before = check.context_before;
                    o.context_after = check.context_after;
                }
                VerificationTier::Rejected => {
                    report.rejected_omissions += 1;
                    report.rejected_unverified_quotes += 1;
                    report.rejected_audit_log.push(RejectedAuditEntry {
                        kind: "omission_quote".to_string(),
                        doc_id: o.primary_source_doc_id.clone(),
                        secondary_doc_id: Some(o.outlet_doc_id.clone()),
                        claim: o.omitted_fact.clone(),
                        quote: Some(o.primary_quote.clone()),
                        reason: "primary_quote failed Tier 1 (Exact) and Tier 2 (NormalizedExact) checks".to_string(),
                    });
                    warn!(
                        batch = %dossier.batch_id,
                        primary = %o.primary_source_doc_id,
                        quote = %o.primary_quote,
                        "Dropped omission whose primary_quote could not be verified in the cited document"
                    );
                    continue;
                }
            }
        }
        let fk = fact_key_for(&o.omitted_fact);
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
        //    Batch-resolve doc_id -> record id once via IN (4.1 index-backed up to 256/4096 keys)
        let commit_sql = "
            BEGIN TRANSACTION;

            LET $doc_rows = (SELECT id, doc_id FROM document WHERE doc_id IN $valid_ids);

            FOR $e IN $entities {
                UPSERT type::record('entity', $e.slug) SET
                    canonical_name = $e.canonical_name,
                    entity_type    = $e.entity_type,
                    aliases        = array::distinct(array::concat(aliases ?? [], $e.aliases))
                RETURN NONE;
            };

            FOR $m IN $mentions {
                LET $doc = (SELECT VALUE id FROM $doc_rows WHERE doc_id = $m.doc_id LIMIT 1)[0];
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
                    LET $doc = (SELECT VALUE id FROM $doc_rows WHERE doc_id = $d_id LIMIT 1)[0];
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
                LET $outlet  = (SELECT VALUE id FROM $doc_rows WHERE doc_id = $o.outlet_doc_id LIMIT 1)[0];
                LET $primary = (SELECT VALUE id FROM $doc_rows WHERE doc_id = $o.primary_doc_id LIMIT 1)[0];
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

    /// Traces multi-hop omission chains using SurrealDB 4.1 weighted, cycle-safe traversal
    /// (`+weight`, `+budget`, `+acyclic`) over `omits_fact.friction`.
    pub async fn trace_weighted_omissions(
        &self,
        start_doc_id: &str,
        max_budget: f64,
    ) -> Result<Vec<String>, FirewallError> {
        let sql = "
            LET $start = (SELECT VALUE id FROM document WHERE doc_id = $doc_id LIMIT 1)[0];
            RETURN IF $start != NONE {
                $start.{..+collect+acyclic+weight=(
                        IF $e.friction != NONE THEN $e.friction ELSE 0.0 END
                    )+budget=$budget}(->($e = omits_fact)->document).doc_id
            } ELSE {
                []
            };
        ";
        let mut res = self
            .db
            .query(sql)
            .bind(("doc_id", start_doc_id.to_string()))
            .bind(("budget", max_budget.max(0.0)))
            .await?;
        let docs: Vec<String> = res.take(1)?;
        Ok(docs)
    }
}

/// Deterministic ASCII slugifier with non-Latin hash fallback for idempotent keys.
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
    let trimmed = out.trim_end_matches('_').to_string();
    if trimmed.is_empty() {
        format!("u_{:016x}", fnv1a_64(input.trim().as_bytes()))
    } else {
        trimmed
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn fact_key_for(omitted_fact: &str) -> String {
    let base = slugify(omitted_fact);
    if base.len() <= 64 {
        base
    } else {
        let prefix = base[..47].trim_end_matches('_');
        format!("{}_{:016x}", prefix, fnv1a_64(omitted_fact.as_bytes()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteVerification {
    pub tier: VerificationTier,
    pub context_before: Option<String>,
    pub context_after: Option<String>,
}

/// Normalizes text deterministically for Tier 2 checking while tracking raw byte spans.
fn normalize_with_spans(input: &str, track_spans: bool) -> (String, Vec<(usize, usize)>) {
    let mut norm = String::with_capacity(input.len());
    let mut spans: Vec<(usize, usize)> = if track_spans {
        Vec::with_capacity(input.len())
    } else {
        Vec::new()
    };

    let bytes = input.as_bytes();
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let mut i = 0usize;
    let mut last_was_space = true;

    while i < chars.len() {
        let (raw_start, ch) = chars[i];
        let raw_end = if i + 1 < chars.len() {
            chars[i + 1].0
        } else {
            bytes.len()
        };

        // Rejoin hyphenated OCR line-breaks: `<word_char>-\r?\n\s*<word_char>` -> remove `-` and whitespace break.
        if ch == '-' && i > 0 && chars[i - 1].1.is_alphanumeric() {
            let mut j = i + 1;
            let mut saw_newline = false;
            while j < chars.len() && chars[j].1.is_whitespace() {
                if chars[j].1 == '\n' || chars[j].1 == '\r' {
                    saw_newline = true;
                }
                j += 1;
            }
            if saw_newline && j < chars.len() && chars[j].1.is_alphanumeric() {
                i = j;
                continue;
            }
        }

        let mapped = match ch {
            '\u{017f}' => 's', // historical long-s
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            '\u{00a0}' => ' ',
            _ => ch,
        };

        if mapped.is_whitespace() {
            if !last_was_space {
                norm.push(' ');
                if track_spans {
                    spans.push((raw_start, raw_end));
                }
                last_was_space = true;
            }
        } else {
            for lc in mapped.to_lowercase() {
                let mut buf = [0u8; 4];
                let enc = lc.encode_utf8(&mut buf);
                norm.push_str(enc);
                if track_spans {
                    for _ in 0..enc.len() {
                        spans.push((raw_start, raw_end));
                    }
                }
            }
            last_was_space = false;
        }
        i += 1;
    }

    while norm.ends_with(' ') {
        norm.pop();
        if track_spans {
            spans.pop();
        }
    }

    (norm, spans)
}

fn extract_context(body: &str, match_start: usize, match_end: usize, radius_chars: usize) -> (Option<String>, Option<String>) {
    let start = match_start.min(body.len());
    let end = match_end.min(body.len());

    let before = if start > 0 && body.is_char_boundary(start) {
        let prefix = &body[..start];
        let cut = prefix
            .char_indices()
            .rev()
            .nth(radius_chars.saturating_sub(1))
            .map(|(idx, _)| idx)
            .unwrap_or(0);
        let snippet = prefix[cut..].trim().to_string();
        if snippet.is_empty() { None } else { Some(snippet) }
    } else {
        None
    };

    let after = if end < body.len() && body.is_char_boundary(end) {
        let suffix = &body[end..];
        let cut = suffix
            .char_indices()
            .nth(radius_chars)
            .map(|(idx, _)| idx)
            .unwrap_or(suffix.len());
        let snippet = suffix[..cut].trim().to_string();
        if snippet.is_empty() { None } else { Some(snippet) }
    } else {
        None
    };

    (before, after)
}

/// 3-tier deterministic quote verification:
/// - Tier 1 (`Exact`): exact substring match on trimmed quote.
/// - Tier 2 (`NormalizedExact`): exact match after deterministic whitespace/quote/dash/OCR-hyphen/long-s normalization.
/// - Tier 3 (`Rejected`): zero-trust rejection (no fuzzy n-gram fallback).
pub fn verify_quote_detailed(quote: &str, body: &str) -> QuoteVerification {
    let trimmed = quote.trim();
    if trimmed.is_empty() || body.is_empty() {
        return QuoteVerification {
            tier: VerificationTier::Rejected,
            context_before: None,
            context_after: None,
        };
    }

    if let Some(pos) = body.find(trimmed) {
        let (before, after) = extract_context(body, pos, pos + trimmed.len(), 180);
        return QuoteVerification {
            tier: VerificationTier::Exact,
            context_before: before,
            context_after: after,
        };
    }

    let (norm_q, _) = normalize_with_spans(trimmed, false);
    if norm_q.is_empty() {
        return QuoteVerification {
            tier: VerificationTier::Rejected,
            context_before: None,
            context_after: None,
        };
    }
    let (norm_b, spans) = normalize_with_spans(body, true);
    if let Some(pos) = norm_b.find(&norm_q) {
        let end_idx = pos + norm_q.len() - 1;
        let raw_start = spans[pos].0;
        let raw_end = spans[end_idx].1;
        let (before, after) = extract_context(body, raw_start, raw_end, 180);
        return QuoteVerification {
            tier: VerificationTier::NormalizedExact,
            context_before: before,
            context_after: after,
        };
    }

    QuoteVerification {
        tier: VerificationTier::Rejected,
        context_before: None,
        context_after: None,
    }
}

/// Checks deterministically whether `quote` passes Tier 1 (`Exact`) or Tier 2 (`NormalizedExact`).
pub fn verify_quote_in_body(quote: &str, body: &str) -> bool {
    verify_quote_detailed(quote, body).tier != VerificationTier::Rejected
}

#[cfg(test)]
mod tests {
    use super::{slugify, verify_quote_detailed, verify_quote_in_body};
    use crate::models::VerificationTier;

    #[test]
    fn tier1_exact_match_extracts_surrounding_context() {
        let body = "Before context section. Article 14: full sunset occurs on 31 December 2028 without renewal. After context follows here.";
        let res = verify_quote_detailed("Article 14: full sunset occurs on 31 December 2028", body);
        assert_eq!(res.tier, VerificationTier::Exact);
        assert_eq!(res.context_before.as_deref(), Some("Before context section."));
        assert_eq!(res.context_after.as_deref(), Some("without renewal. After context follows here."));
    }

    #[test]
    fn tier2_rejoins_ocr_hyphenated_line_breaks() {
        let body = "The committee adopted con-\nstitutional safeguards for depositors.";
        let res = verify_quote_detailed("adopted constitutional safeguards", body);
        assert_eq!(res.tier, VerificationTier::NormalizedExact);
        assert!(res.context_before.as_deref().unwrap().contains("committee"));
        assert!(res.context_after.as_deref().unwrap().contains("for depositors."));
    }

    #[test]
    fn tier2_normalizes_smart_quotes_dashes_and_newlines() {
        let body = "The bank’s “held-to-maturity”\nportfolio —valued at par—\nwas pledged.";
        let res = verify_quote_detailed("bank's \"held-to-maturity\" portfolio -valued at par-", body);
        assert_eq!(res.tier, VerificationTier::NormalizedExact);
        assert!(verify_quote_in_body("bank's \"held-to-maturity\" portfolio -valued at par-", body));
    }

    #[test]
    fn tier2_normalizes_historical_long_s() {
        let body = "Congreſs ſhall have power to regulate the Value thereof.";
        let res = verify_quote_detailed("Congress shall have power to regulate", body);
        assert_eq!(res.tier, VerificationTier::NormalizedExact);
    }

    #[test]
    fn tier3_rejects_paraphrases_even_with_high_word_overlap() {
        let body = "The purchasing power of money is the reciprocal of the level of prices in any economy.";
        let res = verify_quote_detailed(
            "The purchasing power of money equals the inverse of the price level in any economy.",
            body,
        );
        assert_eq!(res.tier, VerificationTier::Rejected);
        assert!(res.context_before.is_none());
        assert!(res.context_after.is_none());
        assert!(!verify_quote_in_body(
            "The purchasing power of money equals the inverse of the price level in any economy.",
            body,
        ));
    }

    #[test]
    fn multibyte_utf8_context_slicing_and_non_latin_slugify_are_safe() {
        let prefix = "é".repeat(200);
        let suffix = "—§".repeat(120);
        let body = format!("{} exact quote here {}", prefix, suffix);
        let res = verify_quote_detailed("exact quote here", &body);
        assert_eq!(res.tier, VerificationTier::Exact);
        assert!(res.context_before.is_some());
        assert!(res.context_after.is_some());
        assert!(slugify("中国人民银行").starts_with("u_"));
    }
}
