//! `GET /ws/v1/conversations/{id}`: the checks at upgrade (rules/B05 §2). The connection itself is in `socket`.

mod socket;

use axum::extract::ws::WebSocketUpgrade;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, header};
use axum::response::Response;
use itsuport_core::auth::{CurrentUser, origin_allowed, session_token};
use itsuport_core::error::{AppError, ErrorCode};
use tracing::Instrument;

use crate::service::ChatServices;
use socket::Socket;

const SUBPROTOCOL: &str = "helpdesk.v1";

fn offers_protocol(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::SEC_WEBSOCKET_PROTOCOL)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|name| name.trim() == SUBPROTOCOL)
}

pub async fn upgrade(
    State(services): State<ChatServices>,
    caller: CurrentUser,
    Path(id): Path<String>,
    headers: HeaderMap,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<Response, AppError> {
    let context = &services.context;
    if !origin_allowed(&headers, &context.config.app) {
        return Err(ErrorCode::Forbidden.into());
    }
    context.gate.owned(context.db.reader(), &id, &caller.id).await?;
    let upgrade = upgrade.map_err(|_| ErrorCode::InvalidPayload)?;
    if !offers_protocol(&headers) {
        return Err(AppError::field("Sec-WebSocket-Protocol"));
    }
    let token = session_token(&headers).ok_or(ErrorCode::Unauthorized)?.to_owned();
    let config = &context.config.chat;
    let subscription = context.hub.subscribe(&id, &caller.id, config.max_sockets_per_user)?;
    let upgrade = upgrade
        .protocols([SUBPROTOCOL])
        .max_frame_size(config.max_frame_bytes)
        .max_message_size(config.max_frame_bytes);
    let span = tracing::info_span!("websocket", conversation_id = %id);
    let services = services.clone();
    Ok(upgrade.on_upgrade(move |stream| {
        Socket::new(services, caller, token, id, stream, subscription)
            .run()
            .instrument(span)
    }))
}
