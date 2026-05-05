//! memory_store.rs: Persistent SQLite memory storage for Abyss Mind.

#![allow(dead_code)]

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
    Row, SqlitePool,
};
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryEntry {
    #[serde(default)]
    pub id: Option<i64>,
    pub content: String,
    pub created_at: DateTime<Utc>,
    pub last_accessed: DateTime<Utc>,
    pub access_count: i64,
    pub importance: f64,
    pub metadata: serde_json::Value,
}

impl MemoryEntry {
    pub fn new(content: String, metadata: serde_json::Value) -> Self {
        let now = Utc::now();

        Self {
            id: None,
            content,
            created_at: now,
            last_accessed: now,
            access_count: 0,
            importance: 0.5,
            metadata,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MemoryStore {
    pool: SqlitePool,
}

impl MemoryStore {
    pub async fn new(database_url: &str) -> Result<Self> {
        let options = SqliteConnectOptions::from_str(database_url)
            .context("Invalid SQLite database URL")?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal);

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await
            .context("Failed to connect to SQLite database")?;

        let store = Self { pool };

        store
            .init_db()
            .await
            .context("Failed to initialize database schema")?;

        Ok(store)
    }

    async fn init_db(&self) -> Result<()> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS memories (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                content TEXT NOT NULL,
                created_at TEXT NOT NULL,
                last_accessed TEXT NOT NULL,
                access_count INTEGER NOT NULL DEFAULT 0,
                importance REAL NOT NULL DEFAULT 0.5,
                metadata TEXT NOT NULL
            );
            "#,
        )
        .execute(&self.pool)
        .await
        .context("Failed to create memories table")?;

        Ok(())
    }

    pub async fn insert_memory(&self, entry: &MemoryEntry) -> Result<MemoryEntry> {
        let metadata = serde_json::to_string(&entry.metadata)
            .context("Failed to serialize memory metadata")?;

        let row = sqlx::query(
            r#"
            INSERT INTO memories (
                content,
                created_at,
                last_accessed,
                access_count,
                importance,
                metadata
            )
            VALUES (?, ?, ?, ?, ?, ?)
            RETURNING id, content, created_at, last_accessed, access_count, importance, metadata;
            "#,
        )
        .bind(&entry.content)
        .bind(entry.created_at.to_rfc3339())
        .bind(entry.last_accessed.to_rfc3339())
        .bind(entry.access_count)
        .bind(entry.importance)
        .bind(metadata)
        .fetch_one(&self.pool)
        .await
        .context("Failed to insert memory")?;

        Self::row_to_memory(row)
    }

    pub async fn get_all_memories(&self) -> Result<Vec<MemoryEntry>> {
        let rows = sqlx::query(
            r#"
            SELECT id, content, created_at, last_accessed, access_count, importance, metadata
            FROM memories;
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .context("Failed to retrieve all memories")?;

        rows.into_iter().map(Self::row_to_memory).collect()
    }

    pub async fn update_access_stats(&self, id: i64) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE memories
            SET last_accessed = ?,
                access_count = access_count + 1
            WHERE id = ?;
            "#,
        )
        .bind(Utc::now().to_rfc3339())
        .bind(id)
        .execute(&self.pool)
        .await
        .with_context(|| format!("Failed to update access stats for memory id: {}", id))?;

        Ok(())
    }

    pub async fn get_memory_by_id(&self, id: i64) -> Result<Option<MemoryEntry>> {
        let row = sqlx::query(
            r#"
            SELECT id, content, created_at, last_accessed, access_count, importance, metadata
            FROM memories
            WHERE id = ?;
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .with_context(|| format!("Failed to retrieve memory with id: {}", id))?;

        match row {
            Some(row) => Ok(Some(Self::row_to_memory(row)?)),
            None => Ok(None),
        }
    }

    pub async fn update_importance(&self, id: i64, importance: f64) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE memories
            SET importance = ?
            WHERE id = ?;
            "#,
        )
        .bind(importance.clamp(0.0, 1.0))
        .bind(id)
        .execute(&self.pool)
        .await
        .with_context(|| format!("Failed to update importance for memory id: {}", id))?;

        Ok(())
    }

    pub async fn count_memories(&self) -> Result<i64> {
        let count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(id)
            FROM memories;
            "#,
        )
        .fetch_one(&self.pool)
        .await
        .context("Failed to count memories")?;

        Ok(count)
    }

    pub async fn delete_memories_older_than(
        &self,
        duration: std::time::Duration,
    ) -> Result<usize> {
        let cutoff = Utc::now() - chrono::Duration::from_std(duration)?;

        let result = sqlx::query(
            r#"
            DELETE FROM memories
            WHERE created_at < ?;
            "#,
        )
        .bind(cutoff.to_rfc3339())
        .execute(&self.pool)
        .await
        .context("Failed to delete old memories")?;

        Ok(result.rows_affected() as usize)
    }

    pub async fn delete_lowest_importance_memories(&self, max_count: i64) -> Result<usize> {
        let current_count = self.count_memories().await?;

        if current_count <= max_count {
            return Ok(0);
        }

        let amount_to_delete = current_count - max_count;

        let result = sqlx::query(
            r#"
            DELETE FROM memories
            WHERE id IN (
                SELECT id
                FROM memories
                ORDER BY importance ASC, last_accessed ASC, created_at ASC
                LIMIT ?
            );
            "#,
        )
        .bind(amount_to_delete)
        .execute(&self.pool)
        .await
        .context("Failed to delete lowest importance memories")?;

        Ok(result.rows_affected() as usize)
    }

    fn row_to_memory(row: sqlx::sqlite::SqliteRow) -> Result<MemoryEntry> {
        let metadata_raw: String = row.try_get("metadata")?;
        let created_at_raw: String = row.try_get("created_at")?;
        let last_accessed_raw: String = row.try_get("last_accessed")?;

        Ok(MemoryEntry {
            id: Some(row.try_get("id")?),
            content: row.try_get("content")?,
            created_at: DateTime::parse_from_rfc3339(&created_at_raw)
                .context("Failed to parse memory created_at timestamp")?
                .with_timezone(&Utc),
            last_accessed: DateTime::parse_from_rfc3339(&last_accessed_raw)
                .context("Failed to parse memory last_accessed timestamp")?
                .with_timezone(&Utc),
            access_count: row.try_get("access_count")?,
            importance: row.try_get("importance")?,
            metadata: serde_json::from_str(&metadata_raw)
                .context("Failed to deserialize memory metadata")?,
        })
    }
}
