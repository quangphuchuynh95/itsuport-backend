//! One connection: replay, live events, commands, heartbeat and access checks.

use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message as Frame, WebSocket, close_code};
use itsuport_core::auth::CurrentUser;
use itsuport_core::error::{AppError, ErrorCode};
use tokio::sync::broadcast::error::RecvError;
use tokio::time::{Instant, timeout};

use crate::dto::{Ack, ClientCommand, ClientFrame, ServerEvent, ServerFrame, SessionReady};
use crate::permissions::REPORT_VIEW_OWN;
use crate::service::ChatServices;
use crate::service::hub::{Signal, Subscription};

/// The client must resume within this time.
const RESUME_WITHIN: Duration = Duration::from_secs(10);
/// A client that takes longer for one frame is too slow; it can resume.
const SEND_WITHIN: Duration = Duration::from_secs(10);

/// Why the connection ends: the close code and a word for the client.
type End = (u16, &'static str);
type Step = ControlFlow<End>;

const GONE: End = (close_code::NORMAL, "");
const TOO_SLOW: End = (close_code::AGAIN, "too_slow");
const UNAUTHORIZED: End = (close_code::POLICY, "unauthorized");
const RESTART: End = (close_code::RESTART, "restart");
const FAILED: End = (close_code::ERROR, "internal_error");
const INVALID: End = (close_code::INVALID, "invalid_payload");
const IDLE: End = (close_code::NORMAL, "idle");

/// Losing the conversation, e.g. with the project membership, is final; the client does not try again.
fn end_of(error: &AppError) -> End {
    if error.code() == ErrorCode::NotFound {
        UNAUTHORIZED
    } else {
        tracing::error!(%error, "cannot read the conversation");
        FAILED
    }
}

pub struct Socket {
    services: ChatServices,
    caller: CurrentUser,
    token: String,
    conversation_id: String,
    stream: WebSocket,
    subscription: Subscription,
    /// The newest durable event the client has.
    sent_seq: i64,
}

impl Socket {
    pub fn new(
        services: ChatServices,
        caller: CurrentUser,
        token: String,
        conversation_id: String,
        stream: WebSocket,
        subscription: Subscription,
    ) -> Self {
        Self {
            services,
            caller,
            token,
            conversation_id,
            stream,
            subscription,
            sent_seq: 0,
        }
    }

    pub async fn run(mut self) {
        let end = match self.resume().await {
            ControlFlow::Break(end) => end,
            ControlFlow::Continue(()) => self.serve().await,
        };
        tracing::debug!(code = end.0, reason = end.1, "websocket closed");
        let close = Frame::Close(Some(CloseFrame {
            code: end.0,
            reason: end.1.into(),
        }));
        // The client may already be gone.
        let _ = timeout(SEND_WITHIN, self.stream.send(close)).await;
    }

    async fn send_text(&mut self, text: String) -> Step {
        match timeout(SEND_WITHIN, self.stream.send(Frame::Text(text.into()))).await {
            Ok(Ok(())) => ControlFlow::Continue(()),
            Ok(Err(_)) => ControlFlow::Break(GONE),
            Err(_) => ControlFlow::Break(TOO_SLOW),
        }
    }

    async fn send(&mut self, frame: &ServerFrame) -> Step {
        match serde_json::to_string(frame) {
            Ok(text) => self.send_text(text).await,
            Err(_) => ControlFlow::Break(FAILED),
        }
    }

    /// Waits for `session.resume` and replays what the client missed. The subscription is older than the replay,
    /// so nothing falls in between.
    async fn resume(&mut self) -> Step {
        let frame = match timeout(RESUME_WITHIN, self.stream.recv()).await {
            Ok(Some(Ok(Frame::Text(text)))) => ClientFrame::parse(&text),
            Ok(None | Some(Err(_) | Ok(Frame::Close(_)))) => return ControlFlow::Break(GONE),
            _ => return ControlFlow::Break(INVALID),
        };
        let Ok(ClientFrame {
            command: ClientCommand::SessionResume(resume),
            ..
        }) = frame
        else {
            return ControlFlow::Break(INVALID);
        };
        let context = &self.services.context;
        let conversation = context
            .gate
            .owned(context.db.reader(), &self.conversation_id, &self.caller)
            .await;
        let conversation = match conversation {
            Ok(conversation) => conversation,
            Err(error) => return ControlFlow::Break(end_of(&error)),
        };
        let ready = |latest_seq| SessionReady {
            conversation_id: conversation.id.clone(),
            latest_seq,
        };
        if resume.last_seq < 0 || resume.last_seq > conversation.latest_seq {
            let reset = ServerEvent::SessionResetRequired(ready(conversation.latest_seq));
            self.send(&ServerFrame::transient(reset)).await?;
            return ControlFlow::Break(GONE);
        }
        self.sent_seq = resume.last_seq;
        self.send_committed().await?;
        let event = ServerEvent::SessionReady(ready(self.sent_seq));
        self.send(&ServerFrame::transient(event)).await
    }

    /// Sends every committed event after the last one sent.
    async fn send_committed(&mut self) -> Step {
        loop {
            let events = self.services.events_after(&self.conversation_id, self.sent_seq).await;
            let events = match events {
                Ok(events) if events.is_empty() => return ControlFlow::Continue(()),
                Ok(events) => events,
                Err(error) => {
                    tracing::error!(%error, "cannot read events");
                    return ControlFlow::Break(FAILED);
                }
            };
            for (seq, event) in events {
                let Ok(text) = ServerFrame::stored(seq, &event) else {
                    return ControlFlow::Break(FAILED);
                };
                self.send_text(text).await?;
                self.sent_seq = seq;
            }
        }
    }

    async fn serve(&mut self) -> End {
        let config = &self.services.context.config.chat;
        let (idle_timeout, mut heartbeat) = (config.idle_timeout(), tokio::time::interval(config.heartbeat()));
        heartbeat.reset();
        let mut last_seen = Instant::now();
        loop {
            let step = tokio::select! {
                frame = self.stream.recv() => {
                    last_seen = Instant::now();
                    match frame {
                        Some(Ok(frame)) => self.on_frame(frame).await,
                        _ => ControlFlow::Break(GONE),
                    }
                }
                signal = self.subscription.signals.recv() => self.on_signal(signal).await,
                changed = self.subscription.access.recv() => match changed {
                    Ok(users) if !users.contains(&self.caller.id) => ControlFlow::Continue(()),
                    _ => self.check_access().await,
                },
                _ = heartbeat.tick() => {
                    if last_seen.elapsed() >= idle_timeout {
                        ControlFlow::Break(IDLE)
                    } else {
                        self.beat().await
                    }
                }
                () = self.subscription.closing.cancelled() => ControlFlow::Break(RESTART),
            };
            if let ControlFlow::Break(end) = step {
                return end;
            }
        }
    }

    async fn on_signal(&mut self, signal: Result<Signal, RecvError>) -> Step {
        match signal {
            // After a lag some deltas are missing, which the committed message makes up for.
            Ok(Signal::Committed) | Err(RecvError::Lagged(_)) => self.send_committed().await,
            Ok(Signal::Delta(event)) => {
                let frame = ServerFrame::transient(Arc::unwrap_or_clone(event));
                self.send(&frame).await
            }
            Err(RecvError::Closed) => ControlFlow::Break(RESTART),
        }
    }

    /// Browsers answer a ping by themselves. An expired session raises no event, so it is checked here too.
    async fn beat(&mut self) -> Step {
        self.check_access().await?;
        match timeout(SEND_WITHIN, self.stream.send(Frame::Ping(Vec::new().into()))).await {
            Ok(Ok(())) => ControlFlow::Continue(()),
            Ok(Err(_)) => ControlFlow::Break(GONE),
            Err(_) => ControlFlow::Break(TOO_SLOW),
        }
    }

    /// Reads the session and the project membership again. Every command runs with these fresh permissions.
    async fn check_access(&mut self) -> Step {
        match self.services.context.authenticator.authenticate(&self.token).await {
            Ok(Some(user)) if user.id == self.caller.id && user.can(REPORT_VIEW_OWN) => {
                self.caller = user;
                let context = &self.services.context;
                let (reader, id) = (context.db.reader(), &self.conversation_id);
                match context.gate.owned(reader, id, &self.caller).await {
                    Ok(_) => ControlFlow::Continue(()),
                    Err(error) => ControlFlow::Break(end_of(&error)),
                }
            }
            Ok(_) => ControlFlow::Break(UNAUTHORIZED),
            Err(error) => {
                tracing::error!(%error, "cannot check the session");
                ControlFlow::Break(FAILED)
            }
        }
    }

    async fn on_frame(&mut self, frame: Frame) -> Step {
        let text = match frame {
            Frame::Text(text) => text,
            Frame::Ping(_) | Frame::Pong(_) => return ControlFlow::Continue(()),
            Frame::Close(_) => return ControlFlow::Break(GONE),
            Frame::Binary(_) => return ControlFlow::Break((close_code::UNSUPPORTED, "invalid_payload")),
        };
        let (id, result) = match ClientFrame::parse(&text) {
            Ok(frame) => (frame.id.clone(), self.execute(frame).await),
            Err((id, error)) => (id, Err(error)),
        };
        let reply = match result {
            Ok(committed_seq) => ServerFrame::reply(
                id,
                ServerEvent::Ack(Ack {
                    accepted: true,
                    committed_seq,
                }),
            ),
            Err(error) => {
                if error.code() == ErrorCode::InternalError {
                    tracing::error!(%error, "command failed");
                }
                ServerFrame::error(id, &error)
            }
        };
        self.send(&reply).await
    }

    async fn execute(&mut self, frame: ClientFrame) -> Result<i64, AppError> {
        let id = frame.id.as_deref();
        self.services
            .execute(&self.caller, &self.conversation_id, id, frame.command)
            .await
    }
}
