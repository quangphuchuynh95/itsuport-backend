//! The registries: what each module crate adds to the app (rules/A00 §7). No module is built yet.

use axum::Router;
use itsuport_core::error::ErrorBody;
use itsuport_core::typescript::TsExport;

use crate::state::AppState;

/// The routes of every module, mounted under `/api/v1`.
pub fn routes(_state: &AppState) -> Router {
    Router::new()
}

/// The wire types of every module.
pub fn ts_types(export: &mut TsExport) {
    export.add::<ErrorBody>();
}
