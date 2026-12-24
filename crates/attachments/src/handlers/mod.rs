//! Multipart uploads and streamed downloads.

use std::fmt::Write;

use axum::body::Body;
use axum::extract::multipart::{MultipartError, MultipartRejection};
use axum::extract::{Multipart, Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use itsuport_core::auth::CurrentUser;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::http::ClientIp;

use crate::dto::Attachment;
use crate::service::AttachmentServices;

type Services = State<AttachmentServices>;

// By value for `map_err`.
#[allow(clippy::needless_pass_by_value)]
fn unreadable(error: MultipartError) -> AppError {
    ErrorCode::from_status(error.status()).into()
}

/// `multipart/form-data` with the fields `conversation_id` and `file`, in this order or the other.
pub async fn upload(
    State(services): Services,
    caller: CurrentUser,
    ip: ClientIp,
    form: Result<Multipart, MultipartRejection>,
) -> Result<(StatusCode, axum::Json<Attachment>), AppError> {
    let mut form = form.map_err(|_| ErrorCode::InvalidPayload)?;
    let (mut conversation_id, mut file) = (None, None);
    while let Some(field) = form.next_field().await.map_err(unreadable)? {
        match field.name() {
            Some("conversation_id") => conversation_id = Some(field.text().await.map_err(unreadable)?),
            Some("file") => {
                let name = field.file_name().unwrap_or_default().to_owned();
                file = Some((name, field.bytes().await.map_err(unreadable)?));
            }
            _ => return Err(ErrorCode::InvalidPayload.into()),
        }
    }
    let conversation_id = conversation_id.ok_or_else(|| AppError::field("conversation_id"))?;
    let (name, content) = file.ok_or_else(|| AppError::field("file"))?;
    let file = services.upload(&caller, ip, &conversation_id, &name, content).await?;
    Ok((StatusCode::CREATED, axum::Json(file)))
}

/// `attachment` with the name in the UTF-8 form of RFC 6266, so no character can break the header.
fn disposition(file_name: &str) -> String {
    let mut value = "attachment; filename*=UTF-8''".to_owned();
    for byte in file_name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            value.push(char::from(byte));
        } else {
            // Writing to a string cannot fail.
            let _ = write!(value, "%{byte:02X}");
        }
    }
    value
}

pub async fn download(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<Response, AppError> {
    let (file, content) = services.download(&caller, &id).await?;
    let text = |value: String| HeaderValue::from_str(&value).map_err(AppError::internal);
    let headers = [
        (header::CONTENT_TYPE, text(file.content_type)?),
        (header::CONTENT_LENGTH, HeaderValue::from(file.size_bytes)),
        (header::CONTENT_DISPOSITION, text(disposition(&file.file_name))?),
        (header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
        (
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; sandbox"),
        ),
        (header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=300")),
    ];
    Ok((headers, Body::from_stream(content)).into_response())
}
