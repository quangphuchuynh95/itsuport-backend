//! A WebSocket client that speaks `helpdesk.v1`.

use std::time::Duration;

use anyhow::{Context, bail};
use axum::http::{HeaderValue, header};
use futures_util::{SinkExt, StreamExt};
use itsuport_core::db::new_id;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use super::User;

/// Only a broken app takes this long.
const PATIENCE: Duration = Duration::from_secs(10);

pub struct ChatClient {
    stream: WebSocketStream<TcpStream>,
    /// The newest durable event seen.
    pub last_seq: i64,
}

impl ChatClient {
    pub async fn connect(address: &str, user: &User, conversation: &str, origin: &str) -> anyhow::Result<Self> {
        let mut request = format!("ws://{address}/ws/v1/conversations/{conversation}").into_client_request()?;
        let headers = request.headers_mut();
        headers.insert(header::COOKIE, HeaderValue::from_str(&user.cookie)?);
        headers.insert(header::ORIGIN, HeaderValue::from_str(origin)?);
        headers.insert(header::SEC_WEBSOCKET_PROTOCOL, HeaderValue::from_static("helpdesk.v1"));
        let tcp = TcpStream::connect(address).await?;
        let (stream, _) = tokio_tungstenite::client_async(request, tcp).await?;
        Ok(Self { stream, last_seq: 0 })
    }

    pub async fn send_text(&mut self, text: String) -> anyhow::Result<()> {
        Ok(self.stream.send(Message::text(text)).await?)
    }

    /// Resumes and answers the replayed frames up to `session.ready`.
    pub async fn resume(&mut self, last_seq: i64) -> anyhow::Result<Vec<Value>> {
        self.last_seq = last_seq;
        let frame = json!({ "v": 1, "type": "session.resume", "data": { "last_seq": last_seq } });
        self.send_text(frame.to_string()).await?;
        self.until("session.ready").await
    }

    /// The next frame, or the close code as an error. Durable events must follow each other without a gap.
    pub async fn next(&mut self) -> anyhow::Result<Value> {
        loop {
            let message = tokio::time::timeout(PATIENCE, self.stream.next())
                .await
                .context("no frame")?;
            match message.context("the connection ended")?? {
                Message::Text(text) => {
                    let frame: Value = serde_json::from_str(&text)?;
                    if let Some(seq) = frame["seq"].as_i64() {
                        anyhow::ensure!(seq == self.last_seq + 1, "{seq} after {}", self.last_seq);
                        self.last_seq = seq;
                    }
                    return Ok(frame);
                }
                Message::Close(frame) => bail!("closed {:?}", frame.map(|frame| u16::from(frame.code))),
                _ => {}
            }
        }
    }

    /// Every frame up to and including the first of this type.
    pub async fn until(&mut self, kind: &str) -> anyhow::Result<Vec<Value>> {
        let mut frames = Vec::new();
        loop {
            let frame = self
                .next()
                .await
                .with_context(|| format!("waiting for {kind} after {frames:?}"))?;
            let found = frame["type"] == kind;
            frames.push(frame);
            if found {
                return Ok(frames);
            }
        }
    }

    /// Sends a command under `id` and answers its `ack` or `error`.
    pub async fn command_as(&mut self, id: &str, kind: &str, data: Value) -> anyhow::Result<Value> {
        self.send_text(json!({ "v": 1, "type": kind, "id": id, "data": data }).to_string())
            .await?;
        loop {
            let frame = self.next().await?;
            if frame["reply_to"] == id {
                return Ok(frame);
            }
        }
    }

    pub async fn command(&mut self, kind: &str, data: Value) -> anyhow::Result<Value> {
        self.command_as(&new_id(), kind, data).await
    }

    pub async fn say(&mut self, text: &str) -> anyhow::Result<Value> {
        self.command("message.send", json!({ "text": text, "attachment_ids": [] }))
            .await
    }
}
