//! memory.rs: Core memory manager for Abyss Mind.
//!
//! This module orchestrates persistent storage, retrieval, caching, and async-safe
//! long-term memory access for the local Abyss Mind assistant.

use anyhow::{Context, Result};
use tokio::sync::RwLock;

use crate::memory_retrieval::{MemoryRetrieval, RetrievedMemory};
use crate::memory_store::{MemoryEntry, MemoryStore};

#[derive(Debug)]
pub struct MemoryManager {
    store: MemoryStore,
    retrieval: MemoryRetrieval,
    memory_cache: RwLock<Vec<MemoryEntry>>,
}

impl MemoryManager {
    pub async fn new(database_url: &str) -> Result<Self> {
        let store = MemoryStore::new(database_url)
            .await
            .context("Failed to initialize MemoryStore")?;

        let retrieval = MemoryRetrieval::new();

        let manager = Self {
            store,
            retrieval,
            memory_cache: RwLock::new(Vec::new()),
        };

        manager
            .refresh_memory_cache()
            .await
            .context("Failed to refresh memory cache during initialization")?;

        Ok(manager)
    }

    pub async fn add_memory(
        &self,
        content: String,
        metadata: serde_json::Value,
    ) -> Result<MemoryEntry> {
        let new_entry = MemoryEntry::new(content, metadata);

        let inserted_entry = self
            .store
            .insert_memory(&new_entry)
            .await
            .context("Failed to insert new memory into store")?;

        {
            let mut cache = self.memory_cache.write().await;
            cache.push(inserted_entry.clone());
        }

        Ok(inserted_entry)
    }

    pub async fn get_relevant_memories(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<RetrievedMemory>> {
        let cached_memories = self.memory_cache.read().await;

        let retrieved = self
            .retrieval
            .retrieve(query, &cached_memories, limit)
            .await
            .context("Failed during memory retrieval process")?;

        drop(cached_memories);

        for item in &retrieved {
            if let Some(id) = item.memory.id {
                let store_clone = self.store.clone();

                tokio::spawn(async move {
                    if let Err(e) = store_clone.update_access_stats(id).await {
                        eprintln!(
                            "Warning: Failed to update access stats for memory {}: {:?}",
                            id, e
                        );
                    }
                });
            }
        }

        let self_clone = self.clone();

        tokio::spawn(async move {
            if let Err(e) = self_clone.refresh_memory_cache().await {
                eprintln!(
                    "Warning: Failed to refresh memory cache after retrieval: {:?}",
                    e
                );
            }
        });

        Ok(retrieved)
    }

    pub async fn refresh_memory_cache(&self) -> Result<()> {
        let all_memories = self
            .store
            .get_all_memories()
            .await
            .context("Failed to retrieve all memories for cache refresh")?;

        let mut cache = self.memory_cache.write().await;
        *cache = all_memories;

        Ok(())
    }

    pub async fn cached_memory_count(&self) -> usize {
        self.memory_cache.read().await.len()
    }
}

impl Clone for MemoryManager {
    fn clone(&self) -> Self {
        let cloned_cache = self
            .memory_cache
            .try_read()
            .map(|cache| cache.clone())
            .unwrap_or_default();

        Self {
            store: self.store.clone(),
            retrieval: self.retrieval.clone(),
            memory_cache: RwLock::new(cloned_cache),
        }
    }
}
