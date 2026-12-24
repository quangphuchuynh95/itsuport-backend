//! The `s3` driver: any S3-compatible service, through `rust-s3`.

use async_trait::async_trait;
use axum::body::Bytes;
use futures_util::StreamExt;
use s3::creds::Credentials;
use s3::error::S3Error;
use s3::{Bucket, Region};
use secrecy::ExposeSecret;

use super::{ObjectStorage, ObjectStream, StorageError};
use crate::config::S3Config;

#[derive(Debug)]
pub struct S3Storage {
    bucket: Box<Bucket>,
}

fn unavailable(error: &S3Error) -> StorageError {
    StorageError::Unavailable(error.to_string())
}

fn check_status(status: u16, action: &str) -> Result<(), StorageError> {
    match status {
        200..=299 => Ok(()),
        404 => Err(StorageError::NotFound),
        400..=499 => Err(StorageError::Refused(format!("{action} answered {status}"))),
        _ => Err(StorageError::Unavailable(format!("{action} answered {status}"))),
    }
}

impl S3Storage {
    /// # Errors
    /// The credentials or the bucket settings are invalid.
    pub fn new(config: &S3Config) -> Result<Self, StorageError> {
        let region = Region::Custom {
            region: config.region.clone(),
            endpoint: config.endpoint.clone(),
        };
        let secret = config.secret_key.expose_secret();
        let credentials = Credentials::new(Some(&config.access_key), Some(secret), None, None, None)
            .map_err(|error| StorageError::Refused(error.to_string()))?;
        let mut bucket = Bucket::new(&config.bucket, region, credentials)
            .map_err(|error| StorageError::Refused(error.to_string()))?;
        if config.path_style {
            bucket = bucket.with_path_style();
        }
        bucket.set_request_timeout(Some(config.timeout()));
        Ok(Self { bucket })
    }
}

#[async_trait]
impl ObjectStorage for S3Storage {
    async fn put(&self, key: &str, content: Bytes, content_type: &str) -> Result<(), StorageError> {
        let response = self
            .bucket
            .put_object_with_content_type(key, &content, content_type)
            .await
            .map_err(|error| unavailable(&error))?;
        check_status(response.status_code(), "PUT")
    }

    async fn get(&self, key: &str) -> Result<ObjectStream, StorageError> {
        let response = self
            .bucket
            .get_object_stream(key)
            .await
            .map_err(|error| unavailable(&error))?;
        check_status(response.status_code, "GET")?;
        Ok(response.map(|chunk| chunk.map_err(std::io::Error::other)).boxed())
    }

    async fn delete(&self, key: &str) -> Result<(), StorageError> {
        let response = self
            .bucket
            .delete_object(key)
            .await
            .map_err(|error| unavailable(&error))?;
        match check_status(response.status_code(), "DELETE") {
            Err(StorageError::NotFound) => Ok(()),
            other => other,
        }
    }

    async fn check(&self) -> Result<(), StorageError> {
        let (_, status) = self
            .bucket
            .list_page(String::new(), None, None, None, Some(1))
            .await
            .map_err(|error| unavailable(&error))?;
        check_status(status, "LIST")
    }
}
