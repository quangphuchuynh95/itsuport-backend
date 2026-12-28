//! Wire shapes of users, roles and sign-in.

use itsuport_core::auth::password;
use itsuport_core::clock::Timestamp;
use itsuport_core::error::AppError;
use itsuport_core::http::{Problems, is_text};
use itsuport_core::mail::is_address;
use serde::{Deserialize, Serialize};
use sqlx::Type;
use ts_rs::TS;

pub const MAX_NAME: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum UserState {
    Active,
    Disabled,
}

/// The signed-in user.
#[derive(Debug, Serialize, TS)]
pub struct Me {
    pub id: String,
    pub email: String,
    pub display_name: String,
    pub role_name: String,
    pub permissions: Vec<String>,
    /// Has the protected Admin role, which sees every project.
    pub is_admin: bool,
    pub organization_name: String,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ForgotPasswordRequest {
    pub email: String,
}

/// Accepts an invite or resets a password with the token of the mailed link.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SetPasswordRequest {
    pub token: String,
    pub password: String,
}

impl SetPasswordRequest {
    pub fn check(&self) -> Result<(), AppError> {
        Problems::new()
            .require(password::is_acceptable(&self.password), "password")
            .finish()
    }
}

/// A user as admins see it.
#[derive(Debug, Clone, Serialize, TS)]
pub struct User {
    pub id: String,
    pub email: String,
    pub display_name: String,
    pub role_id: String,
    pub role_name: String,
    pub state: UserState,
    /// The invite was not accepted yet.
    pub invite_pending: bool,
    pub created_at: Timestamp,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserQuery {
    pub q: Option<String>,
    pub state: Option<UserState>,
    pub role_id: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct InviteRequest {
    pub email: String,
    pub display_name: String,
    pub role_id: String,
}

impl InviteRequest {
    pub fn check(&self) -> Result<(), AppError> {
        Problems::new()
            .require(is_address(&self.email), "email")
            .require(is_text(&self.display_name, MAX_NAME), "display_name")
            .finish()
    }
}

/// Absent keys keep their value.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(optional_fields)]
pub struct UserUpdate {
    pub display_name: Option<String>,
    pub role_id: Option<String>,
    pub state: Option<UserState>,
}

impl UserUpdate {
    pub fn check(&self) -> Result<(), AppError> {
        let name_ok = self.display_name.as_ref().is_none_or(|name| is_text(name, MAX_NAME));
        Problems::new().require(name_ok, "display_name").finish()
    }
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct Role {
    pub id: String,
    pub name: String,
    /// The Admin role, which cannot change.
    pub is_protected: bool,
    pub permissions: Vec<String>,
    pub user_count: u32,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct RoleInput {
    pub name: String,
    pub permissions: Vec<String>,
}

/// Absent keys keep their value.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(optional_fields)]
pub struct RoleUpdate {
    pub name: Option<String>,
    pub permissions: Option<Vec<String>>,
}
