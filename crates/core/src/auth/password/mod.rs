//! Password hashing with argon2id and the password policy (rules/B02 §2).
//!
//! Hashing costs tens of milliseconds of CPU on purpose, so it runs on the blocking pool and never inside a
//! write transaction.

use std::sync::LazyLock;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};

use crate::error::AppError;

/// Shortest accepted password, in characters.
pub const MIN_LENGTH: usize = 10;
/// Longest accepted password, in characters.
pub const MAX_LENGTH: usize = 128;

/// Verified when the account is unknown, so that a sign-in for it is not faster.
static DUMMY_HASH: LazyLock<Option<String>> = LazyLock::new(|| hash_now("no account has this password").ok());

/// Whether the password follows the policy: only its length counts (NIST SP 800-63B).
#[must_use]
pub fn is_acceptable(password: &str) -> bool {
    (MIN_LENGTH..=MAX_LENGTH).contains(&password.chars().count())
}

fn hash_now(password: &str) -> Result<String, argon2::password_hash::Error> {
    // The defaults are argon2id with the parameters of the OWASP cheat sheet.
    Ok(Argon2::default().hash_password(password.as_bytes())?.to_string())
}

fn verify_now(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|hash| Argon2::default().verify_password(password.as_bytes(), &hash).is_ok())
}

/// Hashes a password with a fresh random salt.
///
/// # Errors
/// The random source failed.
pub async fn hash(password: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || hash_now(&password))
        .await
        .map_err(AppError::internal)?
        .map_err(|error| AppError::internal(error.to_string()))
}

/// Checks a password. Without a stored hash it takes as long and answers `false`.
///
/// # Errors
/// The blocking task was cancelled.
pub async fn verify(password: String, stored: Option<String>) -> Result<bool, AppError> {
    tokio::task::spawn_blocking(move || {
        if let Some(stored) = stored {
            return verify_now(&password, &stored);
        }
        if let Some(dummy) = DUMMY_HASH.as_deref() {
            let _ = verify_now(&password, dummy);
        }
        false
    })
    .await
    .map_err(AppError::internal)
}

#[cfg(test)]
mod tests;
