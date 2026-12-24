//! The REST side of conversations.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use itsuport_core::auth::CurrentUser;
use itsuport_core::error::AppError;
use itsuport_core::http::{ClientIp, Json, Params};
use itsuport_core::page::Page;
use itsuport_tickets::TicketSummary;
use serde::Deserialize;

use crate::dto::{Conversation, ConversationCreated, Message, NewConversation};
use crate::service::ChatServices;

type Services = State<ChatServices>;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageQuery {
    cursor: Option<String>,
    limit: Option<u32>,
}

pub async fn create(
    State(services): Services,
    caller: CurrentUser,
    ip: ClientIp,
    headers: HeaderMap,
    Json(request): Json<NewConversation>,
) -> Result<(StatusCode, axum::Json<ConversationCreated>), AppError> {
    let key = headers.get("idempotency-key").and_then(|value| value.to_str().ok());
    let id = services.create(&caller, ip, key.unwrap_or_default(), request).await?;
    Ok((StatusCode::CREATED, axum::Json(ConversationCreated { id })))
}

pub async fn list(
    State(services): Services,
    caller: CurrentUser,
    Params(query): Params<PageQuery>,
) -> Result<axum::Json<Page<TicketSummary>>, AppError> {
    let page = services.list_own(&caller, query.cursor.as_deref(), query.limit).await?;
    Ok(axum::Json(page))
}

pub async fn snapshot(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<axum::Json<Conversation>, AppError> {
    services.snapshot(&caller, &id).await.map(axum::Json)
}

pub async fn messages(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Params(query): Params<PageQuery>,
) -> Result<axum::Json<Page<Message>>, AppError> {
    let page = services
        .own_messages(&caller, &id, query.cursor.as_deref(), query.limit)
        .await?;
    Ok(axum::Json(page))
}

pub async fn ticket_conversation(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Params(query): Params<PageQuery>,
) -> Result<axum::Json<Page<Message>>, AppError> {
    let page = services
        .ticket_messages(&caller, &id, query.cursor.as_deref(), query.limit)
        .await?;
    Ok(axum::Json(page))
}
