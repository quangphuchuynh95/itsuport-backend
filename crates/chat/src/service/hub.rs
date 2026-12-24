//! Wakes the sockets of this process. Durable events are never sent through it: a woken socket reads them from the
//! database after the last one it sent, so none is lost, repeated or out of order (rules/B05 §5).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::events::Subscriber;
use itsuport_identity::AccessChanged;
use sqlx::SqliteConnection;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use crate::dto::{MessageDelta, ServerEvent};

/// Signals a socket may fall behind. After that it reads the database again and has missed only deltas.
const BACKLOG: usize = 512;

#[derive(Debug, Clone)]
pub enum Signal {
    /// New durable events are committed.
    Committed,
    Delta(Arc<ServerEvent>),
}

#[derive(Debug, Default)]
struct State {
    conversations: HashMap<String, broadcast::Sender<Signal>>,
    sockets_per_user: HashMap<String, usize>,
    generations: HashMap<String, CancellationToken>,
}

#[derive(Debug, Clone)]
pub struct ChatHub {
    state: Arc<Mutex<State>>,
    /// Users whose access changed.
    access: broadcast::Sender<Arc<Vec<String>>>,
    closing: CancellationToken,
}

impl Default for ChatHub {
    fn default() -> Self {
        Self {
            state: Arc::default(),
            access: broadcast::channel(BACKLOG).0,
            closing: CancellationToken::new(),
        }
    }
}

/// What one socket listens to. Dropping it frees the user's slot.
#[derive(Debug)]
pub struct Subscription {
    pub signals: broadcast::Receiver<Signal>,
    pub access: broadcast::Receiver<Arc<Vec<String>>>,
    pub closing: CancellationToken,
    hub: ChatHub,
    conversation_id: String,
    user_id: String,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        metrics::gauge!("websocket_connections").decrement(1.0);
        let mut state = self.hub.lock();
        if let Some(count) = state.sockets_per_user.get_mut(&self.user_id) {
            *count -= 1;
            if *count == 0 {
                state.sockets_per_user.remove(&self.user_id);
            }
        }
        // This socket still counts as a receiver.
        let last = state.conversations.get(&self.conversation_id);
        if last.is_some_and(|sender| sender.receiver_count() <= 1) {
            state.conversations.remove(&self.conversation_id);
        }
    }
}

impl ChatHub {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Each change is a single map operation, so a panic cannot leave a half-made one.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// # Errors
    /// `rate_limited` when the user has `max_sockets` open.
    pub fn subscribe(
        &self,
        conversation_id: &str,
        user_id: &str,
        max_sockets: usize,
    ) -> Result<Subscription, AppError> {
        let mut state = self.lock();
        let count = state.sockets_per_user.entry(user_id.to_owned()).or_default();
        if *count >= max_sockets {
            return Err(ErrorCode::RateLimited.into());
        }
        *count += 1;
        let sender = state
            .conversations
            .entry(conversation_id.to_owned())
            .or_insert_with(|| broadcast::channel(BACKLOG).0);
        let signals = sender.subscribe();
        metrics::gauge!("websocket_connections").increment(1.0);
        Ok(Subscription {
            signals,
            access: self.access.subscribe(),
            closing: self.closing.clone(),
            hub: self.clone(),
            conversation_id: conversation_id.to_owned(),
            user_id: user_id.to_owned(),
        })
    }

    fn send(&self, conversation_id: &str, signal: Signal) {
        if let Some(sender) = self.lock().conversations.get(conversation_id) {
            // Without receivers there is nobody to wake.
            let _ = sender.send(signal);
        }
    }

    /// Call it after the commit.
    pub fn committed(&self, conversation_id: &str) {
        self.send(conversation_id, Signal::Committed);
    }

    pub fn delta(&self, conversation_id: &str, delta: MessageDelta) {
        let event = Arc::new(ServerEvent::MessageDelta(delta));
        self.send(conversation_id, Signal::Delta(event));
    }

    /// The token that cancels a generation of this process.
    #[must_use]
    pub fn start_generation(&self, id: &str) -> CancellationToken {
        let token = CancellationToken::new();
        self.lock().generations.insert(id.to_owned(), token.clone());
        token
    }

    pub fn end_generation(&self, id: &str) {
        self.lock().generations.remove(id);
    }

    pub fn cancel_generation(&self, id: &str) {
        if let Some(token) = self.lock().generations.get(id) {
            token.cancel();
        }
    }

    pub fn close_all(&self) {
        self.closing.cancel();
    }
}

/// Sockets check the access of their user again.
#[async_trait]
impl Subscriber<AccessChanged> for ChatHub {
    async fn on_event(&self, _tx: &mut SqliteConnection, _event: &AccessChanged) -> Result<(), AppError> {
        Ok(())
    }

    fn on_committed(&self, event: &AccessChanged) {
        // Without sockets there is nobody to tell.
        let _ = self.access.send(Arc::new(event.user_ids.clone()));
    }
}
