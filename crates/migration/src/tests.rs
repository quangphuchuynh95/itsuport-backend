use sqlx::sqlite::SqliteConnectOptions;

use super::*;

#[tokio::test]
async fn a_database_is_current_only_after_up() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let options = SqliteConnectOptions::new()
        .filename(folder.path().join("app.db"))
        .create_if_missing(true);
    let pool = SqlitePool::connect_with(options).await?;
    assert!(!is_current(&pool).await?);
    up(&pool).await?;
    assert!(is_current(&pool).await?);
    up(&pool).await?;
    Ok(())
}
