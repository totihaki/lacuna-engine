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
    pub async fn build_and_lock_dossier(
        &self,
        seed_embedding: Vec<f32>,
        lookback_days: i64,
    ) -> Result<LockedDossier, BatcherError> {
        let sql = format!(
            "SELECT
                doc_id,
                source,
                published_at,
                body,
                token_count,
                vector::distance::knn() AS dist
             FROM document
             WHERE embedding <|{k}, {ef}|> $seed_vec
               AND published_at >= time::now() - type::duration(string::concat($days, 'd'))
               AND synth_status IN ['pending', 'synthesized']
             ORDER BY dist ASC;",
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
        let mut manifest_ids = Vec::with_capacity(selected.len());

        for doc in &selected {
            valid_doc_ids.insert(doc.doc_id.clone());
            doc_bodies.insert(doc.doc_id.clone(), doc.body.trim().to_string());
            manifest_ids.push(doc.doc_id.clone());

            prefix.push_str(&format!(
                "=== DOC_ID: {} | SOURCE: {} | DATE: {} ===\n{}\n\n",
                doc.doc_id,
                doc.source,
                doc.published_at.to_rfc3339(),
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
        })
    }
}
