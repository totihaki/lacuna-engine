use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use surrealdb::types::SurrealValue;

/// Document fetched from SurrealDB for dossier packing.
#[derive(Debug, Clone, SurrealValue, Serialize, Deserialize)]
pub struct CandidateDoc {
    pub doc_id: String,
    pub source: String,
    pub published_at: DateTime<Utc>,
    pub body: String,
    pub token_count: i64,
    pub dist: Option<f64>,
}

/// Persisted batch manifest acting as the Citation Firewall's ground truth.
#[derive(Debug, Clone, SurrealValue, Serialize, Deserialize)]
pub struct BatchManifest {
    pub batch_id: String,
    pub created_at: DateTime<Utc>,
    pub total_tokens: i64,
    pub doc_ids: Vec<String>,
    pub status: String, // "locked" | "synthesized" | "failed"
}

/// In-memory locked dossier passed verbatim as Savant's cached prefix.
#[derive(Debug, Clone)]
pub struct LockedDossier {
    pub batch_id: String,
    pub total_tokens: i64,
    pub serialized_prefix: String,
    pub valid_doc_ids: HashSet<String>,
    /// Ground-truth normalized/raw document bodies keyed by `doc_id` for deterministic quote checking.
    pub doc_bodies: HashMap<String, String>,
    /// Publication timestamps/dates keyed by `doc_id` for causal chronology checks.
    pub doc_dates: HashMap<String, String>,
}

// --- SubQ Savant Structured Output Payloads ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pass1EntityOutput {
    pub entities: Vec<ExtractedEntity>,
    pub mentions: Vec<ExtractedMention>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedEntity {
    pub canonical_name: String,
    pub entity_type: String,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedMention {
    pub doc_id: String,
    pub canonical_name: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pass2FramingOutput {
    pub frames: Vec<ExtractedFrame>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedFrame {
    pub label: String,
    pub signature_terms: Vec<String>,
    #[serde(deserialize_with = "deserialize_flexible_utc")]
    pub first_seen_at: DateTime<Utc>,
    pub propagating_doc_ids: Vec<String>,
}

/// Parses RFC3339 timestamps as well as historical years/ranges (e.g. "1771", "1771-1911", "1842-05-12").
fn deserialize_flexible_utc<'de, D>(deserializer: D) -> Result<DateTime<Utc>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    let s = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Ok(dt.with_timezone(&Utc));
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        if let Some(ndt) = d.and_hms_opt(0, 0, 0) {
            return Ok(DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc));
        }
    }
    let bytes = s.as_bytes();
    for w in bytes.windows(4) {
        if w.iter().all(|b| b.is_ascii_digit()) {
            if let Ok(year) = std::str::from_utf8(w).unwrap_or("").parse::<i32>() {
                if (1000..=2100).contains(&year) {
                    if let Some(d) = NaiveDate::from_ymd_opt(year, 1, 1) {
                        if let Some(ndt) = d.and_hms_opt(0, 0, 0) {
                            return Ok(DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc));
                        }
                    }
                }
            }
        }
    }
    let fallback = NaiveDate::from_ymd_opt(1900, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    Ok(DateTime::<Utc>::from_naive_utc_and_offset(fallback, Utc))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationTier {
    Exact,
    NormalizedExact,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RejectedAuditEntry {
    pub kind: String, // "mention" | "frame_edge" | "omission_id" | "omission_chronology" | "omission_quote"
    pub doc_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_doc_id: Option<String>,
    pub claim: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pass3OmissionOutput {
    pub omissions: Vec<ExtractedOmission>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExtractedOmission {
    pub outlet_doc_id: String,
    pub primary_source_doc_id: String,
    pub omitted_fact: String,
    pub primary_quote: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_tier: Option<VerificationTier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_after: Option<String>,
}

/// Audit metrics returned by the Citation Firewall after writeback.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct FirewallReport {
    pub batch_id: String,
    pub accepted_entities: usize,
    pub accepted_mentions: usize,
    pub rejected_mentions: usize,
    pub accepted_frames: usize,
    pub rejected_frame_edges: usize,
    pub accepted_omissions: usize,
    pub rejected_omissions: usize,
    #[serde(default)]
    pub rejected_unverified_quotes: usize,
    #[serde(default)]
    pub rejected_chronology_violations: usize,
    #[serde(default)]
    pub omission_candidates_total: usize,
    #[serde(default)]
    pub verified_exact: usize,
    #[serde(default)]
    pub verified_normalized: usize,
    #[serde(default)]
    pub rejected_audit_log: Vec<RejectedAuditEntry>,
}

/// Complete serializable output bundle for viewer and Track B forensic reports.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoBundle {
    pub batch_id: String,
    pub doc_count: usize,
    pub approx_tokens: i64,
    pub doc_sources: Vec<DocSummary>,
    pub telemetry: Vec<crate::savant::PassTelemetry>,
    pub firewall_report: FirewallReport,
    pub pass1: Pass1EntityOutput,
    pub pass2: Pass2FramingOutput,
    pub pass3: Pass3OmissionOutput,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocSummary {
    pub doc_id: String,
    pub source: String,
    pub published_at: String,
    pub doc_type: String,
    pub approx_tokens: i64,
}

#[cfg(test)]
mod tests {
    use super::ExtractedFrame;
    use chrono::Datelike;

    #[test]
    fn historical_date_formats_deserialize() {
        for (date_str, expected_year) in [
            ("1771", 1771),
            ("1771-1911", 1771),
            ("1842-05-12", 1842),
            ("1771-01-01T00:00:00Z", 1771),
        ] {
            let payload = format!(
                r#"{{"label":"test","signature_terms":["a"],"first_seen_at":"{}","propagating_doc_ids":["ED_1"]}}"#,
                date_str
            );
            let frame: ExtractedFrame = serde_json::from_str(&payload).expect("frame should deserialize");
            assert_eq!(frame.first_seen_at.year(), expected_year);
        }
    }
}
