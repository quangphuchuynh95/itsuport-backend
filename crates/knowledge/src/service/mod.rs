//! Import and search.

mod split;

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use itsuport_core::clock::Clock;
use itsuport_core::db::Db;
use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;

use crate::repository::{self, DocumentRow, Passage};

/// Words of a question that are searched, longest first.
const MAX_WORDS: usize = 24;

#[derive(Debug, thiserror::Error)]
pub enum KnowledgeError {
    #[error("cannot read {0}: {1}")]
    Read(PathBuf, #[source] std::io::Error),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// What an import did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    pub unchanged: usize,
}

#[derive(Debug, Clone)]
pub struct KnowledgeServices {
    db: Db,
    clock: Arc<dyn Clock>,
}

/// The `.md` and `.txt` files below `root` with their relative paths. `README.md` describes the folder and is skipped.
async fn read_folder(root: &Path) -> Result<Vec<(String, String)>, KnowledgeError> {
    let mut files = Vec::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        let failed = |error| KnowledgeError::Read(folder.clone(), error);
        let mut entries = tokio::fs::read_dir(&folder).await.map_err(failed)?;
        while let Some(entry) = entries.next_entry().await.map_err(failed)? {
            let path = entry.path();
            // Links are not followed, so nothing outside the folder is imported.
            let kind = entry.file_type().await.map_err(failed)?;
            let is_document = path
                .extension()
                .is_some_and(|extension| extension == "md" || extension == "txt");
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && is_document && entry.file_name() != "README.md" {
                let text = tokio::fs::read_to_string(&path).await;
                let text = text.map_err(|error| KnowledgeError::Read(path.clone(), error))?;
                let source = path.strip_prefix(root).unwrap_or(&path).to_string_lossy();
                files.push((source.replace('\\', "/"), text));
            }
        }
    }
    files.sort();
    Ok(files)
}

fn version(text: &str) -> String {
    Sha256::digest(text).iter().fold(String::new(), |mut hex, byte| {
        // Writing to a string cannot fail.
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// Any word of the question may match; BM25 ranks the passages.
fn match_expression(question: &str) -> Option<String> {
    let mut words: Vec<String> = question
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 1)
        .map(str::to_lowercase)
        .collect();
    words.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()).then_with(|| a.cmp(b)));
    words.dedup();
    words.truncate(MAX_WORDS);
    let quoted: Vec<String> = words.iter().map(|word| format!("\"{word}\"")).collect();
    (!quoted.is_empty()).then(|| quoted.join(" OR "))
}

impl KnowledgeServices {
    #[must_use]
    pub fn new(db: Db, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    async fn store(&self, tx: &mut SqliteConnection, source: &str, text: &str) -> Result<(), KnowledgeError> {
        let title = split::title(text).unwrap_or(source);
        let document = DocumentRow {
            source: source.to_owned(),
            folder: source.split_once('/').map(|(folder, _)| folder.to_owned()),
            title: title.to_owned(),
            version: version(text),
            updated_at: self.clock.now(),
        };
        repository::replace(tx, &document, text, &split::passages(title, text)).await?;
        Ok(())
    }

    /// Makes the database match the folder: new and changed files are stored, missing ones removed.
    ///
    /// # Errors
    /// A file cannot be read or is not UTF-8, or the database fails. Nothing changes then.
    pub async fn import(&self, folder: &Path) -> Result<ImportReport, KnowledgeError> {
        let files = read_folder(folder).await?;
        let known = repository::list(self.db.reader()).await?;
        let mut report = ImportReport::default();
        let mut tx = self.db.begin_write().await?;
        for (source, text) in &files {
            let current = known.iter().find(|document| document.source == *source);
            if current.is_some_and(|document| document.version == version(text)) {
                report.unchanged += 1;
            } else {
                self.store(&mut tx, source, text).await?;
                report.changed.push(source.clone());
            }
        }
        for document in known {
            if !files.iter().any(|(source, _)| *source == document.source) {
                repository::delete(&mut tx, &document.source).await?;
                report.removed.push(document.source);
            }
        }
        tx.commit().await?;
        Ok(report)
    }

    /// Splits and indexes the stored documents again, e.g. after the splitting has changed.
    ///
    /// # Errors
    /// The database fails.
    pub async fn reindex(&self) -> Result<usize, KnowledgeError> {
        let mut tx = self.db.begin_write().await?;
        let documents = repository::texts(&mut tx).await?;
        for (source, text) in &documents {
            self.store(&mut tx, source, text).await?;
        }
        tx.commit().await?;
        Ok(documents.len())
    }

    /// # Errors
    /// The database fails.
    pub async fn list(&self) -> Result<Vec<DocumentRow>, KnowledgeError> {
        Ok(repository::list(self.db.reader()).await?)
    }

    /// The passages that fit `question` best, from shared documents and those of the project.
    ///
    /// # Errors
    /// The database fails.
    pub async fn search(&self, project_key: &str, question: &str, limit: u32) -> Result<Vec<Passage>, sqlx::Error> {
        match match_expression(question) {
            Some(expression) => repository::search(self.db.reader(), project_key, &expression, limit).await,
            None => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests;
