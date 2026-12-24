//! Object storage behind our own trait (rules/A00 §2.1). `storage.driver` picks the adapter.

mod local;
mod s3;

use std::fmt::Debug;
use std::sync::Arc;

use async_trait::async_trait;
use axum::body::Bytes;
use futures_util::stream::BoxStream;

use crate::config::{StorageConfig, StorageDriver};
use crate::db::new_id;
use crate::error::{AppError, ErrorCode};

pub use local::LocalStorage;
pub use s3::S3Storage;

/// Why a storage call failed. The text never holds credentials.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("the object does not exist")]
    NotFound,
    /// The service is unreachable or failing; trying again may help.
    #[error("storage is unavailable: {0}")]
    Unavailable(String),
    /// The settings or the request are wrong; trying again cannot help.
    #[error("storage refused the call: {0}")]
    Refused(String),
}

impl From<StorageError> for AppError {
    fn from(error: StorageError) -> Self {
        match error {
            StorageError::NotFound => ErrorCode::NotFound.into(),
            StorageError::Unavailable(reason) => {
                tracing::warn!(reason, "object storage is unavailable");
                ErrorCode::TemporarilyUnavailable.into()
            }
            StorageError::Refused(_) => Self::internal(error),
        }
    }
}

/// The content of an object, in chunks.
pub type ObjectStream = BoxStream<'static, Result<Bytes, std::io::Error>>;

/// A generated key, `<prefix>/<uuid>`. Names chosen by users never become keys (rules/B04 §1).
#[must_use]
pub fn new_key(prefix: &str) -> String {
    format!("{prefix}/{}", new_id())
}

/// Private objects by key.
#[async_trait]
pub trait ObjectStorage: Send + Sync + Debug {
    /// Creates or replaces an object.
    async fn put(&self, key: &str, content: Bytes, content_type: &str) -> Result<(), StorageError>;
    async fn get(&self, key: &str) -> Result<ObjectStream, StorageError>;
    /// Deletes an object. A missing one is not an error.
    async fn delete(&self, key: &str) -> Result<(), StorageError>;
    /// Whether the store answers and the settings are accepted.
    async fn check(&self) -> Result<(), StorageError>;
}

/// The adapter that `storage.driver` names.
///
/// # Errors
/// The settings are missing or invalid.
pub fn build(config: &StorageConfig) -> Result<Arc<dyn ObjectStorage>, StorageError> {
    match (config.driver, &config.s3) {
        (StorageDriver::Local, _) => Ok(Arc::new(LocalStorage::new(config.local_dir.clone()))),
        (StorageDriver::S3, Some(s3)) => Ok(Arc::new(S3Storage::new(s3)?)),
        (StorageDriver::S3, None) => Err(StorageError::Refused("[storage.s3] is missing".to_owned())),
    }
}

#[cfg(test)]
mod tests;
