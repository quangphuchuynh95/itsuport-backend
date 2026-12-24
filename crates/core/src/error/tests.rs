use http_body_util::BodyExt;
use rstest::rstest;
use serde_json::{Value, json};

use super::*;

async fn parts(error: AppError) -> anyhow::Result<(StatusCode, Value)> {
    let response = error.into_response();
    let status = response.status();
    let bytes = response.into_body().collect().await?.to_bytes();
    Ok((status, serde_json::from_slice(&bytes)?))
}

#[rstest]
#[case(ErrorCode::InvalidPayload, 400, "invalid_payload")]
#[case(ErrorCode::Unauthorized, 401, "unauthorized")]
#[case(ErrorCode::Forbidden, 403, "forbidden")]
#[case(ErrorCode::NotFound, 404, "not_found")]
#[case(ErrorCode::MethodNotAllowed, 405, "method_not_allowed")]
#[case(ErrorCode::RequestTimeout, 408, "request_timeout")]
#[case(ErrorCode::Conflict, 409, "conflict")]
#[case(ErrorCode::IdempotencyConflict, 409, "idempotency_conflict")]
#[case(ErrorCode::PayloadTooLarge, 413, "payload_too_large")]
#[case(ErrorCode::RateLimited, 429, "rate_limited")]
#[case(ErrorCode::TemporarilyUnavailable, 503, "temporarily_unavailable")]
#[case(ErrorCode::InternalError, 500, "internal_error")]
#[tokio::test]
async fn codes_map_to_status_and_body(
    #[case] code: ErrorCode,
    #[case] status: u16,
    #[case] word: &str,
) -> anyhow::Result<()> {
    let (got, body) = parts(code.into()).await?;
    assert_eq!(got.as_u16(), status);
    assert_eq!(body, json!({ "errors": [{ "code": word, "message": code.message() }] }));
    Ok(())
}

#[tokio::test]
async fn internal_hides_its_source() -> anyhow::Result<()> {
    let (status, body) = parts(AppError::internal("secret detail")).await?;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!body.to_string().contains("secret"));
    Ok(())
}
