//! Business rules of sign-in, users and roles.

pub mod access;
pub mod auth;
mod bootstrap;
pub mod links;
pub mod roles;
pub mod users;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use itsuport_core::auth::{Authenticator, Permission};
use itsuport_core::clock::{Clock, Timestamp};
use itsuport_core::config::{AppInfoConfig, AuthConfig};
use itsuport_core::db::Db;
use itsuport_core::events::Publisher;
use itsuport_core::jobs::JobQueue;
use itsuport_core::mail::Mailer;
use itsuport_core::rate_limit::RateLimiter;
use time::Duration;

use crate::dto::UserState;
use crate::events::AccessChanged;
use crate::repository::users::{self as users_repository, UserName};

pub use bootstrap::Bootstrap;

/// What the services share.
#[derive(Debug)]
pub struct IdentityContext {
    pub db: Db,
    pub clock: Arc<dyn Clock>,
    pub jobs: JobQueue,
    pub mailer: Arc<dyn Mailer>,
    pub limiter: Arc<RateLimiter>,
    pub app: Arc<AppInfoConfig>,
    pub config: AuthConfig,
    /// Every permission of every module.
    pub catalog: Vec<Permission>,
    pub access_changed: Publisher<AccessChanged>,
}

impl IdentityContext {
    /// Sessions without activity since then have ended.
    pub(crate) fn idle_since(&self, now: Timestamp) -> Timestamp {
        now.minus(Duration::hours(self.config.session_idle_hours))
    }
}

/// The state of the identity routes and the public API of the module.
#[derive(Debug, Clone)]
pub struct IdentityServices {
    pub context: Arc<IdentityContext>,
    pub(crate) auth: auth::AuthService,
    pub(crate) users: users::UserService,
    pub(crate) roles: roles::RoleService,
}

impl IdentityServices {
    #[must_use]
    pub fn new(context: IdentityContext) -> Self {
        let context = Arc::new(context);
        Self {
            auth: auth::AuthService::new(context.clone()),
            users: users::UserService::new(context.clone()),
            roles: roles::RoleService::new(context.clone()),
            context,
        }
    }

    #[must_use]
    pub fn authenticator(&self) -> Arc<dyn Authenticator> {
        Arc::new(access::SessionAuthenticator::new(self.context.clone()))
    }

    #[must_use]
    pub fn bootstrap(&self) -> Bootstrap {
        Bootstrap::new(self.context.clone())
    }

    /// Names of users, in any order. Unknown ids are left out.
    ///
    /// # Errors
    /// The query fails.
    pub async fn user_names(&self, ids: &[&str]) -> Result<Vec<UserName>, sqlx::Error> {
        users_repository::names(self.context.db.reader(), ids).await
    }

    /// Active users whose name or address contains `text`, by address.
    ///
    /// # Errors
    /// The query fails.
    pub async fn find_users(&self, text: Option<&str>, limit: u32) -> Result<Vec<UserName>, sqlx::Error> {
        let filter = users_repository::Filter {
            text: text.map(str::trim).filter(|text| !text.is_empty()),
            state: Some(UserState::Active),
            ..users_repository::Filter::default()
        };
        let rows = users_repository::list(self.context.db.reader(), filter, limit).await?;
        let users = rows.into_iter().take(limit as usize).map(|row| UserName {
            id: row.id,
            display_name: row.display_name,
            email: row.email,
        });
        Ok(users.collect())
    }
}
