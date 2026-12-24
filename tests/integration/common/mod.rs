//! Shared setup: the full router over a temporary database.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use itsuport_backend::state::AppState;
use itsuport_core::config::{AppConfig, DatabaseConfig, HttpConfig, LogConfig, ServerConfig};
use itsuport_core::db::Db;
use serde_json::Value;
use tower::ServiceExt;

pub struct TestApp {
    router: Router,
    pub db: Db,
    /// Removed with the test.
    _folder: tempfile::TempDir,
}

impl TestApp {
    /// An app over an empty database, before `app migrate`.
    pub async fn unmigrated() -> anyhow::Result<Self> {
        let folder = tempfile::tempdir()?;
        let config = AppConfig {
            server: ServerConfig::default(),
            http: HttpConfig::default(),
            database: DatabaseConfig::at(folder.path().join("app.db")),
            log: LogConfig::default(),
        };
        let db = Db::open(&config.database).await?;
        let state = AppState {
            config: Arc::new(config),
            db: db.clone(),
        };
        Ok(Self {
            router: itsuport_backend::app::router(&state),
            db,
            _folder: folder,
        })
    }

    pub async fn new() -> anyhow::Result<Self> {
        let app = Self::unmigrated().await?;
        itsuport_migration::up(app.db.writer()).await?;
        Ok(app)
    }

    /// Status and JSON body of a `GET`.
    pub async fn get(&self, path: &str) -> anyhow::Result<(u16, Value)> {
        let response = self
            .router
            .clone()
            .oneshot(Request::get(path).body(Body::empty())?)
            .await?;
        let status = response.status().as_u16();
        let body = response.into_body().collect().await?.to_bytes();
        Ok((status, serde_json::from_slice(&body)?))
    }
}
