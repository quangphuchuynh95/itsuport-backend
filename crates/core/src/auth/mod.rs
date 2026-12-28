//! Who is calling and what they may do (rules/B02). The `identity` module implements [`Authenticator`].

pub mod guard;
mod origin;
pub mod password;
pub mod secret_token;
mod session;

use std::collections::BTreeSet;

pub use guard::{Guard, GuardedRouter, RouteInfo};
pub use origin::{check_origin, origin_allowed};
pub use session::{Authenticator, SESSION_COOKIE, attach_user, session_token};

/// The signed-in caller, resolved from the database on every request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentUser {
    pub id: String,
    pub session_id: String,
    pub permissions: BTreeSet<String>,
    /// Has the protected Admin role, which sees every project.
    pub is_admin: bool,
}

impl CurrentUser {
    #[must_use]
    pub fn can(&self, permission: &str) -> bool {
        self.permissions.contains(permission)
    }
}

/// One entry of the permission catalog. Each module lists its own in `permissions.rs`.
pub type Permission = &'static str;
