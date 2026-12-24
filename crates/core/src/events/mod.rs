//! Events between modules (rules/B03 §5): a module publishes a fact about its own data and the modules above it
//! react, without the publisher knowing them.

use std::fmt::Debug;
use std::sync::Arc;

use async_trait::async_trait;
use sqlx::SqliteConnection;

use crate::error::AppError;

/// Reacts to the events of a module below.
#[async_trait]
pub trait Subscriber<E: Sync>: Send + Sync + Debug {
    /// Runs in the publisher's write transaction. It may only write rows or enqueue jobs.
    async fn on_event(&self, tx: &mut SqliteConnection, event: &E) -> Result<(), AppError>;

    /// Runs after that transaction has committed, to wake whoever waits. It must not fail or block.
    fn on_committed(&self, _event: &E) {}
}

/// The subscribers of one event type, fixed at startup.
#[derive(Debug)]
pub struct Publisher<E>(Arc<[Arc<dyn Subscriber<E>>]>);

impl<E> Clone for Publisher<E> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<E> Default for Publisher<E> {
    fn default() -> Self {
        Self(Arc::new([]))
    }
}

impl<E: Sync> Publisher<E> {
    #[must_use]
    pub fn new(subscribers: Vec<Arc<dyn Subscriber<E>>>) -> Self {
        Self(subscribers.into())
    }

    /// Call it inside the transaction of the change.
    ///
    /// # Errors
    /// A subscriber failed; the transaction must be rolled back.
    pub async fn publish(&self, tx: &mut SqliteConnection, event: &E) -> Result<(), AppError> {
        for subscriber in self.0.iter() {
            subscriber.on_event(tx, event).await?;
        }
        Ok(())
    }

    /// Call it after the commit.
    pub fn committed(&self, event: &E) {
        for subscriber in self.0.iter() {
            subscriber.on_committed(event);
        }
    }
}
