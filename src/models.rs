use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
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
    pub first_seen_at: DateTime<Utc>,
    pub propagating_doc_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pass3OmissionOutput {
    pub omissions: Vec<ExtractedOmission>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedOmission {
    pub outlet_doc_id: String,
    pub primary_source_doc_id: String,
    pub omitted_fact: String,
    pub primary_quote: String,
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
