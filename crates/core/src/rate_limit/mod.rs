//! Fixed-window limits per account and per client address, kept in memory (rules/B01 §6). One process serves the
//! app, so no shared store is needed.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use time::Duration;

use crate::clock::{Clock, Timestamp};
use crate::config::{Limit, RateLimitConfig};
use crate::error::{AppError, ErrorCode};
use crate::http::ClientIp;

/// Windows kept before expired ones are dropped.
const PRUNE_AT: usize = 10_000;

/// What is counted together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bucket {
    Login,
    ForgotPassword,
    Token,
    Report,
    Upload,
    Message,
}

#[derive(Debug, Clone, Copy)]
struct Window {
    ends: Timestamp,
    count: u32,
}

#[derive(Debug)]
pub struct RateLimiter {
    config: RateLimitConfig,
    clock: Arc<dyn Clock>,
    windows: Mutex<HashMap<(Bucket, String), Window>>,
}

impl RateLimiter {
    #[must_use]
    pub fn new(config: RateLimitConfig, clock: Arc<dyn Clock>) -> Self {
        Self {
            config,
            clock,
            windows: Mutex::new(HashMap::new()),
        }
    }

    fn limit(&self, bucket: Bucket) -> Limit {
        match bucket {
            Bucket::Login => self.config.login,
            Bucket::ForgotPassword => self.config.forgot_password,
            Bucket::Token => self.config.token,
            Bucket::Report => self.config.report,
            Bucket::Upload => self.config.upload,
            Bucket::Message => self.config.message,
        }
    }

    /// [`RateLimiter::check`] for the account and, when it is known, the client address.
    ///
    /// # Errors
    /// `rate_limited` when either window is full.
    pub fn check_both(&self, bucket: Bucket, account: &str, ip: ClientIp) -> Result<(), AppError> {
        if let Some(ip) = ip.0 {
            self.check(bucket, &ip.to_string())?;
        }
        self.check(bucket, account)
    }

    /// Counts one request of `subject`, an account or an address.
    ///
    /// # Errors
    /// `rate_limited` when the window is full.
    pub fn check(&self, bucket: Bucket, subject: &str) -> Result<(), AppError> {
        if !self.config.enabled {
            return Ok(());
        }
        let limit = self.limit(bucket);
        let now = self.clock.now();
        // Only counters: a panic elsewhere cannot leave one half-written.
        let mut windows = self.windows.lock().unwrap_or_else(PoisonError::into_inner);
        if windows.len() >= PRUNE_AT {
            windows.retain(|_, window| now < window.ends);
        }
        let fresh = Window {
            ends: now.plus(Duration::seconds(limit.window_secs.into())),
            count: 0,
        };
        let window = windows.entry((bucket, subject.to_owned())).or_insert(fresh);
        if now >= window.ends {
            *window = fresh;
        }
        if window.count >= limit.max {
            return Err(ErrorCode::RateLimited.into());
        }
        window.count += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
