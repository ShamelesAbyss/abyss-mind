//! memory_retrieval.rs: Implements the logic for retrieving relevant memories.
//!
//! This module focuses on finding memories semantically related to a given query,
//! incorporating scoring based on relevance, recency, frequency, and importance.
//! Uses a lightweight keyword/token approach (no external NLP deps).

use crate::memory_store::MemoryEntry;
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};

/// A memory entry combined with its calculated relevance score.
/// Used for ranking and returning retrieval results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetrievedMemory {
    /// The original memory entry.
    pub memory: MemoryEntry,
    /// The calculated relevance score for this memory relative to the query.
    pub score: f64,
}

/// Manages the retrieval of relevant memories.
#[derive(Debug, Clone, Default)]
pub struct MemoryRetrieval {}

impl MemoryRetrieval {
    /// Creates a new `MemoryRetrieval` instance.
    pub fn new() -> Self {
        Self {}
    }

    /// Retrieves a list of memories most relevant to the given query.
    pub async fn retrieve(
        &self,
        query: &str,
        all_memories: &[MemoryEntry],
        limit: usize,
    ) -> Result<Vec<RetrievedMemory>> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }

        let query_terms = self.tokenize_text(query);
        if query_terms.is_empty() {
            return Ok(Vec::new());
        }

        let mut scored_memories: Vec<RetrievedMemory> = all_memories
            .iter()
            .map(|memory| {
                let score = self.score_memory(&query_terms, memory);
                RetrievedMemory {
                    memory: memory.clone(),
                    score,
                }
            })
            .filter(|rm| rm.score > 0.0)
            .collect();

        // Sort descending by score
        scored_memories.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        Ok(scored_memories.into_iter().take(limit).collect())
    }

    /// Calculates a combined relevance score for a memory.
    fn score_memory(&self, query_terms: &[String], memory: &MemoryEntry) -> f64 {
        let memory_terms = self.tokenize_text(&memory.content);

        // 1. Keyword overlap
        let mut overlap = 0.0;
        for q in query_terms {
            if memory_terms.contains(q) {
                overlap += 1.0;
            }
        }

        if !query_terms.is_empty() {
            overlap /= query_terms.len() as f64;
        }

        // 2. Recency (exponential decay)
        let now = Utc::now();
        let age_seconds = (now - memory.last_accessed).num_seconds() as f64;

        let half_life_seconds = 7.0 * 24.0 * 3600.0; // 1 week
        let decay_constant = f64::ln(2.0) / half_life_seconds;

        let recency_score = (-decay_constant * age_seconds.max(0.0))
            .exp()
            .max(0.0)
            .min(1.0);

        // 3. Frequency
        let frequency_score = (memory.access_count as f64 / 10.0).min(1.0);

        // 4. Importance
        let importance_score = memory.importance.clamp(0.0, 1.0);

        // Weighted total score
        let mut total_score = 0.0;
        total_score += overlap * 0.6;
        total_score += recency_score * 0.2;
        total_score += frequency_score * 0.1;
        total_score += importance_score * 0.1;

        total_score
    }

    /// Tokenizes text into lowercase alphanumeric words.
    fn tokenize_text(&self, text: &str) -> Vec<String> {
        text.to_lowercase()
            .split_whitespace()
            .map(|word| {
                word.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>()
            })
            .filter(|cleaned| !cleaned.is_empty())
            .collect()
    }
}
