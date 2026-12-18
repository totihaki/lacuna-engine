use crate::models::{BatchManifest, CandidateDoc, LockedDossier};
use chrono::Utc;
use std::collections::{HashMap, HashSet};
use surrealdb::engine::any::Any;
use surrealdb::Surreal;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum BatcherError {
    #[error("SurrealDB error: {0}")]
    Db(#[from] surrealdb::Error),
    #[error("No eligible pending documents found for seed cluster")]
    EmptyCluster,
}

pub struct SmartBatcher {
    db: Surreal<Any>,
    /// Hard ceiling for the dossier prefix (e.g. 3_850_000 tokens for 4M-context headroom).
    max_tokens: i64,
    /// Maximum KNN candidates to pull before token-budget trimming.
    knn_k: usize,
    /// HNSW/DISKANN search effort parameter.
    knn_effort: usize,
}

impl SmartBatcher {
    pub fn new(db: Surreal<Any>, max_tokens: i64, knn_k: usize, knn_effort: usize) -> Self {
        Self {
            db,
            max_tokens,
            knn_k,
            knn_effort,
        }
    }

    /// Packs a thematically coherent, chronologically sorted dossier and locks its manifest.
    /// Uses an unfiltered inner KNN (`k * 2`) so SurrealDB 4.1 `QUANTIZER BINARY` activates.
    pub async fn build_and_lock_dossier(
        &self,
        seed_embedding: Vec<f32>,
        lookback_days: i64,
    ) -> Result<LockedDossier, BatcherError> {
        let k_over = (self.knn_k * 2).max(self.knn_k);
        let sql = format!(
            "SELECT * FROM (
                SELECT
                    doc_id,
                    source,
                    published_at,
                    body,
                    token_count,
                    synth_status,
                    vector::distance::knn() AS dist
                FROM document
                WHERE embedding <|{k_over}, {ef}|> $seed_vec
             )
             WHERE published_at >= time::now() - type::duration(string::concat($days, 'd'))
               AND synth_status IN ['pending', 'synthesized']
             ORDER BY dist ASC
             LIMIT {k};",
            k_over = k_over,
            k = self.knn_k,
            ef = self.knn_effort
        );

        let mut response = self
            .db
            .query(sql)
            .bind(("seed_vec", seed_embedding))
            .bind(("days", lookback_days))
            .await?;

        let candidates: Vec<CandidateDoc> = response.take(0)?;
        self.pack_and_lock(candidates).await
    }

    /// Hybrid BM25 + binary-quantized HNSW dossier builder using SurrealDB 4.1 `search::rrf()`.
    pub async fn build_hybrid_dossier(
        &self,
        query_text: &str,
        seed_embedding: Vec<f32>,
        lookback_days: i64,
    ) -> Result<LockedDossier, BatcherError> {
        let k_over = (self.knn_k * 2).max(self.knn_k);
        let sql = format!(
            "LET $ft = (
                SELECT
                    id, doc_id, source, published_at, body, token_count,
                    search::score(1) AS score
                FROM document
                WHERE body @1@ $query_text
                  AND published_at >= time::now() - type::duration(string::concat($days, 'd'))
                  AND synth_status IN ['pending', 'synthesized']
                ORDER BY score DESC
                LIMIT {k}
            );
            LET $vs = (
                SELECT * FROM (
                    SELECT
                        id, doc_id, source, published_at, body, token_count, synth_status,
                        vector::similarity::cosine(embedding, $seed_vec) AS score
                    FROM document
                    WHERE embedding <|{k_over}, {ef}|> $seed_vec
                )
                WHERE published_at >= time::now() - type::duration(string::concat($days, 'd'))
                  AND synth_status IN ['pending', 'synthesized']
                ORDER BY score DESC
                LIMIT {k}
            );
            RETURN search::rrf([$ft, $vs], {k});",
            k_over = k_over,
            k = self.knn_k,
            ef = self.knn_effort
        );

        let mut response = self
            .db
            .query(sql)
            .bind(("query_text", query_text.to_string()))
            .bind(("seed_vec", seed_embedding))
            .bind(("days", lookback_days))
            .await?;

        let candidates: Vec<CandidateDoc> = response.take(2)?;
        self.pack_and_lock(candidates).await
    }

    async fn pack_and_lock(&self, candidates: Vec<CandidateDoc>) -> Result<LockedDossier, BatcherError> {
        if candidates.is_empty() {
            return Err(BatcherError::EmptyCluster);
        }

        let mut selected = Vec::new();
        let mut running_tokens: i64 = 0;
        let mut seen_ids = HashSet::new();

        for doc in candidates {
            if !seen_ids.insert(doc.doc_id.clone()) {
                continue;
            }
            let cost = doc.token_count + 32;
            if running_tokens + cost > self.max_tokens {
                continue;
            }
            running_tokens += cost;
            selected.push(doc);
        }

        if selected.is_empty() {
            return Err(BatcherError::EmptyCluster);
        }

        // Sort strictly chronologically so Savant sees temporal propagation cleanly
        // and the prefix remains byte-for-byte deterministic across cached passes.
        selected.sort_by(|a, b| {
            a.published_at
                .cmp(&b.published_at)
                .then_with(|| a.doc_id.cmp(&b.doc_id))
        });

        let batch_id = format!("batch_{}", Uuid::now_v7().simple());
        let mut prefix = String::with_capacity((running_tokens as usize) * 4);
        let mut valid_doc_ids = HashSet::with_capacity(selected.len());
        let mut doc_bodies = HashMap::with_capacity(selected.len());
        let mut doc_dates = HashMap::with_capacity(selected.len());
        let mut manifest_ids = Vec::with_capacity(selected.len());

        for doc in &selected {
            let dt_str = doc.published_at.to_rfc3339();
            valid_doc_ids.insert(doc.doc_id.clone());
            doc_bodies.insert(doc.doc_id.clone(), doc.body.trim().to_string());
            doc_dates.insert(doc.doc_id.clone(), dt_str.clone());
            manifest_ids.push(doc.doc_id.clone());

            prefix.push_str(&format!(
                "=== DOC_ID: {} | SOURCE: {} | DATE: {} ===\n{}\n\n",
                doc.doc_id,
                doc.source,
                dt_str,
                doc.body.trim()
            ));
        }

        let manifest = BatchManifest {
            batch_id: batch_id.clone(),
            created_at: Utc::now(),
            total_tokens: running_tokens,
            doc_ids: manifest_ids.clone(),
            status: "locked".to_string(),
        };

        let lock_sql = "
            BEGIN TRANSACTION;
            CREATE type::record('synthesis_batch', $batch_id) CONTENT $manifest;
            UPDATE document SET synth_status = 'batched' WHERE doc_id IN $doc_ids;
            COMMIT TRANSACTION;
        ";

        self.db
            .query(lock_sql)
            .bind(("batch_id", batch_id.clone()))
            .bind(("manifest", manifest))
            .bind(("doc_ids", manifest_ids))
            .await?
            .check()?;

        Ok(LockedDossier {
            batch_id,
            total_tokens: running_tokens,
            serialized_prefix: prefix,
            valid_doc_ids,
            doc_bodies,
            doc_dates,
        })
    }
}
