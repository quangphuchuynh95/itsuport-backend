//! Resolves session tokens. Role and user changes apply on the next request, because nothing is cached.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use itsuport_core::auth::{Authenticator, CurrentUser, secret_token};
use itsuport_core::error::AppError;
use time::Duration;

use super::IdentityContext;
use crate::repository::sessions;

/// Activity is written at most this often, so reading does not cost a write per request.
const TOUCH_EVERY: Duration = Duration::minutes(5);

#[derive(Debug)]
pub struct SessionAuthenticator {
    context: Arc<IdentityContext>,
}

impl SessionAuthenticator {
    pub fn new(context: Arc<IdentityContext>) -> Self {
        Self { context }
    }
}

#[async_trait]
impl Authenticator for SessionAuthenticator {
    async fn authenticate(&self, token: &str) -> Result<Option<CurrentUser>, AppError> {
        let context = &self.context;
        let now = context.clock.now();
        let pool = context.db.reader();
        let hash = secret_token::sha256_hex(token);
        let Some(session) = sessions::find_live(pool, &hash, now, context.idle_since(now)).await? else {
            return Ok(None);
        };
        if now.since(session.last_seen_at) >= TOUCH_EVERY {
            let mut tx = context.db.begin_write().await?;
            sessions::touch(&mut tx, &session.id, now).await?;
            tx.commit().await?;
        }
        let permissions: BTreeSet<String> = if session.is_protected {
            context.catalog.iter().map(|&key| key.to_owned()).collect()
        } else {
            sessions::permissions(pool, &session.role_id)
                .await?
                .into_iter()
                .collect()
        };
        Ok(Some(CurrentUser {
            id: session.user_id,
            session_id: session.id,
            permissions,
            is_admin: session.is_protected,
        }))
    }
}
