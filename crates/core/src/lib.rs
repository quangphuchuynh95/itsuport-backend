//! Cross-cutting code without business logic (rules/A00 §3).

pub mod audit;
pub mod auth;
pub mod clock;
pub mod config;
pub mod db;
pub mod error;
pub mod events;
pub mod http;
pub mod jobs;
pub mod mail;
pub mod masking;
pub mod middleware;
pub mod page;
pub mod rate_limit;
pub mod storage;
pub mod telemetry;
pub mod typescript;
