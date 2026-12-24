use super::*;

async fn open(folder: &tempfile::TempDir) -> anyhow::Result<Db> {
    Ok(Db::open(&DatabaseConfig::at(folder.path().join("nested/app.db"))).await?)
}

#[tokio::test]
async fn both_pools_use_the_required_pragmas() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let db = open(&folder).await?;
    for pool in [db.writer(), db.reader()] {
        let journal: String = sqlx::query_scalar("PRAGMA journal_mode").fetch_one(pool).await?;
        let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys").fetch_one(pool).await?;
        let synchronous: i64 = sqlx::query_scalar("PRAGMA synchronous").fetch_one(pool).await?;
        let busy_timeout: i64 = sqlx::query_scalar("PRAGMA busy_timeout").fetch_one(pool).await?;
        assert_eq!(
            (journal.as_str(), foreign_keys, synchronous, busy_timeout),
            ("wal", 1, 1, 5000)
        );
    }
    Ok(())
}

#[tokio::test]
async fn readers_see_committed_writes_and_cannot_write() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let db = open(&folder).await?;
    let mut tx = db.begin_write().await?;
    sqlx::query("CREATE TABLE t (n INTEGER)").execute(&mut *tx).await?;
    sqlx::query("INSERT INTO t VALUES (7)").execute(&mut *tx).await?;
    tx.commit().await?;

    let n: i64 = sqlx::query_scalar("SELECT n FROM t").fetch_one(db.reader()).await?;
    assert_eq!(n, 7);
    let write = sqlx::query("INSERT INTO t VALUES (8)").execute(db.reader()).await;
    assert!(write.is_err());
    Ok(())
}

#[tokio::test]
async fn the_bundled_sqlite_has_fts5() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let db = open(&folder).await?;
    sqlx::query("CREATE VIRTUAL TABLE docs USING fts5(body)")
        .execute(db.writer())
        .await?;
    Ok(())
}
