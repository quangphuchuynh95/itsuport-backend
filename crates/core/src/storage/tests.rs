use futures_util::TryStreamExt;

use super::*;
use crate::config::S3Config;

async fn read(storage: &dyn ObjectStorage, key: &str) -> anyhow::Result<Vec<u8>> {
    let chunks: Vec<Bytes> = storage.get(key).await?.try_collect().await?;
    Ok(chunks.concat())
}

/// What every adapter must do (rules/A00 §2.1).
async fn contract(storage: &dyn ObjectStorage) -> anyhow::Result<()> {
    storage.check().await?;
    let key = new_key("contract-tests");
    assert!(matches!(storage.get(&key).await, Err(StorageError::NotFound)));
    storage.put(&key, Bytes::from_static(b"one"), "text/plain").await?;
    assert_eq!(read(storage, &key).await?, b"one");
    storage.put(&key, Bytes::from(vec![7; 300_000]), "image/png").await?;
    assert_eq!(read(storage, &key).await?, vec![7; 300_000]);
    storage.delete(&key).await?;
    assert!(matches!(storage.get(&key).await, Err(StorageError::NotFound)));
    storage.delete(&key).await?;
    Ok(())
}

#[tokio::test]
async fn local_follows_the_contract() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    contract(&LocalStorage::new(folder.path().join("objects"))).await
}

fn dev_s3(endpoint: &str) -> S3Config {
    S3Config {
        endpoint: endpoint.to_owned(),
        region: "us-east-1".to_owned(),
        bucket: "it-intake-attachments".to_owned(),
        path_style: true,
        access_key: "devkey".to_owned(),
        secret_key: "devsecret".into(),
        timeout_secs: 5,
    }
}

#[tokio::test]
#[ignore = "needs the dev services (rules/A01 §3)"]
async fn s3_follows_the_contract() -> anyhow::Result<()> {
    contract(&S3Storage::new(&dev_s3("http://127.0.0.1:55444"))?).await
}

#[tokio::test]
async fn an_unreachable_s3_is_unavailable() -> anyhow::Result<()> {
    // Port 9 (discard) has no listener.
    let storage = S3Storage::new(&dev_s3("http://127.0.0.1:9"))?;
    assert!(matches!(storage.check().await, Err(StorageError::Unavailable(_))));
    Ok(())
}

#[tokio::test]
async fn local_keys_cannot_leave_the_folder() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let storage = LocalStorage::new(folder.path().to_owned());
    for key in ["../secret", "/etc/passwd", "a//b", "a\\b", ""] {
        assert!(matches!(storage.get(key).await, Err(StorageError::Refused(_))), "{key}");
    }
    Ok(())
}
