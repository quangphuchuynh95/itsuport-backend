//! The `local` driver: objects are files under one folder. For development and tests.

use std::io::ErrorKind;
use std::path::PathBuf;

use async_trait::async_trait;
use axum::body::Bytes;
use futures_util::StreamExt;
use tokio_util::io::ReaderStream;

use super::{ObjectStorage, ObjectStream, StorageError};
use crate::db::new_id;

#[derive(Debug, Clone)]
pub struct LocalStorage {
    root: PathBuf,
}

impl From<std::io::Error> for StorageError {
    fn from(error: std::io::Error) -> Self {
        if error.kind() == ErrorKind::NotFound {
            Self::NotFound
        } else {
            Self::Unavailable(error.to_string())
        }
    }
}

impl LocalStorage {
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// The file of `key`, which must stay inside the folder.
    fn path(&self, key: &str) -> Result<PathBuf, StorageError> {
        let safe = !key.contains('\\') && key.split('/').all(|part| !matches!(part, "" | "." | ".."));
        if safe {
            Ok(self.root.join(key))
        } else {
            Err(StorageError::Refused("invalid object key".to_owned()))
        }
    }
}

#[async_trait]
impl ObjectStorage for LocalStorage {
    async fn put(&self, key: &str, content: Bytes, _content_type: &str) -> Result<(), StorageError> {
        let path = self.path(key)?;
        if let Some(folder) = path.parent() {
            tokio::fs::create_dir_all(folder).await?;
        }
        // Write, then rename: a reader never sees half a file.
        let partial = path.with_file_name(format!(".{}.tmp", new_id()));
        tokio::fs::write(&partial, &content).await?;
        if let Err(error) = tokio::fs::rename(&partial, &path).await {
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(error.into());
        }
        Ok(())
    }

    async fn get(&self, key: &str) -> Result<ObjectStream, StorageError> {
        let file = tokio::fs::File::open(self.path(key)?).await?;
        Ok(ReaderStream::new(file).boxed())
    }

    async fn delete(&self, key: &str) -> Result<(), StorageError> {
        match tokio::fs::remove_file(self.path(key)?).await {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    async fn check(&self) -> Result<(), StorageError> {
        tokio::fs::create_dir_all(&self.root).await?;
        Ok(())
    }
}
