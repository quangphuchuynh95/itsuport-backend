//! The config tables of reports: chat, tickets, attachments, knowledge and retention.

use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

/// `[chat]`: the intake conversation and its sockets (rules/B05).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ChatConfig {
    /// A chat refuses new messages this long after its last one.
    pub close_after_days: i64,
    pub heartbeat_secs: u64,
    /// A socket that sends nothing, not even a pong, is closed after this.
    pub idle_timeout_secs: u64,
    pub max_frame_bytes: usize,
    pub max_message_chars: usize,
    pub max_sockets_per_user: usize,
}

impl Default for ChatConfig {
    fn default() -> Self {
        Self {
            close_after_days: 30,
            heartbeat_secs: 30,
            idle_timeout_secs: 90,
            max_frame_bytes: 65_536,
            max_message_chars: 8000,
            max_sockets_per_user: 10,
        }
    }
}

impl ChatConfig {
    #[must_use]
    pub fn heartbeat(&self) -> Duration {
        Duration::from_secs(self.heartbeat_secs.max(1))
    }

    #[must_use]
    pub fn idle_timeout(&self) -> Duration {
        Duration::from_secs(self.idle_timeout_secs)
    }

    pub(super) fn check(&self) -> Result<(), String> {
        if self.close_after_days < 1 {
            return Err("chat.close_after_days must be at least 1".to_owned());
        }
        if self.idle_timeout_secs <= self.heartbeat_secs {
            return Err("chat.idle_timeout_secs must be longer than chat.heartbeat_secs".to_owned());
        }
        Ok(())
    }
}

/// `[tickets]`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct TicketsConfig {
    /// A report still collecting is submitted this long after its last message.
    pub intake_idle_timeout_minutes: i64,
}

impl Default for TicketsConfig {
    fn default() -> Self {
        Self {
            intake_idle_timeout_minutes: 30,
        }
    }
}

/// `[attachments]` (rules/B04).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AttachmentsConfig {
    pub max_upload_bytes: usize,
    /// Total of one conversation.
    pub max_conversation_bytes: i64,
    /// An upload that no message uses is deleted after this.
    pub orphan_retention_hours: i64,
}

impl Default for AttachmentsConfig {
    fn default() -> Self {
        Self {
            max_upload_bytes: 10 * 1024 * 1024,
            max_conversation_bytes: 100 * 1024 * 1024,
            orphan_retention_hours: 24,
        }
    }
}

/// `[knowledge]` (rules/B07 §4).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct KnowledgeConfig {
    pub directory: PathBuf,
    /// Passages given to the AI in one turn.
    pub max_passages: u32,
}

impl Default for KnowledgeConfig {
    fn default() -> Self {
        Self {
            directory: PathBuf::from("knowledge"),
            max_passages: 3,
        }
    }
}

/// `[retention]`: absent keys keep the data forever.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct RetentionConfig {
    /// Days after a ticket was closed until its attachments are deleted.
    pub attachments_days: Option<i64>,
    /// Days after a ticket was closed until the whole report is deleted.
    pub closed_reports_days: Option<i64>,
}
