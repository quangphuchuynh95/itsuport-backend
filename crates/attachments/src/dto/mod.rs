use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use ts_rs::TS;

/// A file as clients see it. Its content is at `/api/v1/attachments/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, FromRow)]
pub struct Attachment {
    pub id: String,
    pub file_name: String,
    pub content_type: String,
    #[ts(type = "number")]
    pub size_bytes: i64,
}

impl Attachment {
    #[must_use]
    pub fn is_image(&self) -> bool {
        self.content_type.starts_with("image/")
    }
}
