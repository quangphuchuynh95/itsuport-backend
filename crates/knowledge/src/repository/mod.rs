//! SQL of the documents and their passages.

use itsuport_core::clock::Timestamp;
use itsuport_core::db::new_id;
use sqlx::{FromRow, SqliteConnection, SqlitePool};

#[derive(Debug, Clone, FromRow)]
pub struct DocumentRow {
    pub source: String,
    /// The key of the only project that the document is for. `None`: it is for every project.
    pub folder: Option<String>,
    pub title: String,
    pub version: String,
    pub updated_at: Timestamp,
}

/// A part of a document that fits a question.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Passage {
    pub title: String,
    pub source: String,
    pub heading: String,
    pub text: String,
}

pub async fn list(pool: &SqlitePool) -> Result<Vec<DocumentRow>, sqlx::Error> {
    sqlx::query_as("SELECT source, folder, title, version, updated_at FROM knowledge_documents ORDER BY source")
        .fetch_all(pool)
        .await
}

/// `(source, text)` of every document.
pub async fn texts(tx: &mut SqliteConnection) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT source, text FROM knowledge_documents ORDER BY source")
        .fetch_all(tx)
        .await
}

/// Replaces a document with its passages.
pub async fn replace(
    tx: &mut SqliteConnection,
    document: &DocumentRow,
    text: &str,
    passages: &[(String, String)],
) -> Result<(), sqlx::Error> {
    delete(&mut *tx, &document.source).await?;
    let id = new_id();
    sqlx::query(
        "INSERT INTO knowledge_documents (id, source, folder, title, text, version, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&document.source)
    .bind(&document.folder)
    .bind(&document.title)
    .bind(text)
    .bind(&document.version)
    .bind(document.updated_at)
    .execute(&mut *tx)
    .await?;
    for (heading, text) in passages {
        sqlx::query("INSERT INTO knowledge_passages (document_id, heading, text) VALUES (?, ?, ?)")
            .bind(&id)
            .bind(heading)
            .bind(text)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

pub async fn delete(tx: &mut SqliteConnection, source: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM knowledge_documents WHERE source = ?")
        .bind(source)
        .execute(tx)
        .await?;
    Ok(())
}

/// The best passages for an FTS5 expression, from shared documents and those of one project. A match in the heading
/// weighs more.
pub async fn search(
    pool: &SqlitePool,
    project_key: &str,
    expression: &str,
    limit: u32,
) -> Result<Vec<Passage>, sqlx::Error> {
    sqlx::query_as(
        "SELECT d.title, d.source, p.heading, p.text
         FROM knowledge_passages_fts f
         JOIN knowledge_passages p ON p.id = f.rowid
         JOIN knowledge_documents d ON d.id = p.document_id
         WHERE knowledge_passages_fts MATCH ? AND (d.folder IS NULL OR d.folder = ?)
         ORDER BY bm25(knowledge_passages_fts, 3.0, 1.0) LIMIT ?",
    )
    .bind(expression)
    .bind(project_key)
    .bind(limit)
    .fetch_all(pool)
    .await
}
