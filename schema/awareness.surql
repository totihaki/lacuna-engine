-- SurrealDB 4.0 Unified Schema for mimir-savant-bridge
-- Vector (HNSW / DISKANN) + Graph with composite UNIQUE indexes for idempotent writeback

-- 1. Core ingested document table (Fast Path target)
DEFINE TABLE document SCHEMAFULL;
DEFINE FIELD doc_id       ON document TYPE string;
DEFINE FIELD source       ON document TYPE string;
DEFINE FIELD published_at ON document TYPE datetime;
DEFINE FIELD content_hash ON document TYPE string;
DEFINE FIELD body         ON document TYPE string;
DEFINE FIELD token_count  ON document TYPE int;
DEFINE FIELD embedding    ON document TYPE option<array<float>>;
DEFINE FIELD synth_status ON document TYPE string DEFAULT 'pending'; -- pending | batched | synthesized

DEFINE INDEX idx_doc_id   ON document FIELDS doc_id UNIQUE;
DEFINE INDEX idx_doc_hash ON document FIELDS content_hash UNIQUE;
DEFINE INDEX idx_doc_time ON document FIELDS published_at;
DEFINE INDEX idx_doc_vec  ON document FIELDS embedding HNSW DIMENSION 768 DIST COSINE TYPE F32;

-- 2. Locked synthesis batch manifest (Citation Firewall ground truth)
DEFINE TABLE synthesis_batch SCHEMAFULL;
DEFINE FIELD batch_id     ON synthesis_batch TYPE string;
DEFINE FIELD created_at   ON synthesis_batch TYPE datetime DEFAULT time::now();
DEFINE FIELD total_tokens ON synthesis_batch TYPE int DEFAULT 0;
DEFINE FIELD doc_ids      ON synthesis_batch TYPE array<string> DEFAULT [];
DEFINE FIELD status       ON synthesis_batch TYPE string DEFAULT 'locked'; -- locked | synthesized | failed

-- 3. Canonical entities & narrative frames (Deep Path targets)
DEFINE TABLE entity SCHEMAFULL;
DEFINE FIELD canonical_name ON entity TYPE string;
DEFINE FIELD entity_type    ON entity TYPE string; -- person | org | legislation | think_tank
DEFINE FIELD aliases        ON entity TYPE array<string> DEFAULT [];
DEFINE FIELD embedding      ON entity TYPE option<array<float>>;

DEFINE TABLE frame_pattern SCHEMAFULL;
DEFINE FIELD label           ON frame_pattern TYPE string;
DEFINE FIELD signature_terms ON frame_pattern TYPE array<string>;
DEFINE FIELD first_seen_at   ON frame_pattern TYPE datetime;
DEFINE FIELD batch_id        ON frame_pattern TYPE string;

-- 4. Typed graph relation tables with composite UNIQUE indexes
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
