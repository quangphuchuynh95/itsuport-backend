//! The composition root: what the app builds once and shares.

use std::sync::Arc;

use itsuport_core::config::AppConfig;
use itsuport_core::db::Db;

/// Shared by the router. Modules receive their own services struct, never this type (rules/A00 §2).
#[derive(Debug, Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub db: Db,
}
