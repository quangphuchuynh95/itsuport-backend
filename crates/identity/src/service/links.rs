//! One-time links for invites and password resets.

use itsuport_core::auth::secret_token;
use itsuport_core::error::AppError;
use sqlx::SqliteConnection;
use time::Duration;

use super::IdentityContext;
use crate::repository::tokens::{self, TokenKind};

impl IdentityContext {
    /// Stores a new token for the user and answers its link. Older links of the same kind stop working.
    pub(crate) async fn create_link(
        &self,
        tx: &mut SqliteConnection,
        user_id: &str,
        kind: TokenKind,
    ) -> Result<String, AppError> {
        let (lifetime, path) = match kind {
            TokenKind::Invite => (Duration::hours(self.config.invite_ttl_hours), "invite"),
            TokenKind::Reset => (Duration::minutes(self.config.reset_ttl_minutes), "reset"),
        };
        let token = secret_token::generate();
        let now = self.clock.now();
        let hash = secret_token::sha256_hex(&token);
        tokens::replace(tx, user_id, kind, &hash, now, now.plus(lifetime)).await?;
        Ok(format!("{}/{path}/{token}", self.app.public_url))
    }
}
