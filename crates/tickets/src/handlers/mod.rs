//! Parse the input, call the service, map the output.

use axum::extract::{Path, State};
use itsuport_core::auth::CurrentUser;
use itsuport_core::error::AppError;
use itsuport_core::http::{Json, Params};
use itsuport_core::page::Page;
use itsuport_identity::UserName;
use serde::Deserialize;

use crate::dto::{
    ArchiveChange, ArchivedCount, BoardQuery, ReporterQuery, StatusChange, Ticket, TicketActivity, TicketBoard,
    TicketQuery, TicketSummary, TicketUpdate,
};
use crate::service::TicketServices;

type Services = State<TicketServices>;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageQuery {
    cursor: Option<String>,
    limit: Option<u32>,
}

pub async fn list(
    State(services): Services,
    caller: CurrentUser,
    Params(query): Params<TicketQuery>,
) -> Result<axum::Json<Page<TicketSummary>>, AppError> {
    services.list(&caller, query).await.map(axum::Json)
}

pub async fn board(
    State(services): Services,
    caller: CurrentUser,
    Params(query): Params<BoardQuery>,
) -> Result<axum::Json<TicketBoard>, AppError> {
    services.board(&caller, query).await.map(axum::Json)
}

pub async fn reporters(
    State(services): Services,
    caller: CurrentUser,
    Params(query): Params<ReporterQuery>,
) -> Result<axum::Json<Vec<UserName>>, AppError> {
    let reporters = services.reporters(&caller, query.q.as_deref()).await?;
    Ok(axum::Json(reporters))
}

pub async fn detail(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<axum::Json<Ticket>, AppError> {
    services.get(&caller, &id).await.map(axum::Json)
}

pub async fn edit(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Json(change): Json<TicketUpdate>,
) -> Result<axum::Json<Ticket>, AppError> {
    services.edit(&caller, &id, change).await.map(axum::Json)
}

pub async fn change_status(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Json(change): Json<StatusChange>,
) -> Result<axum::Json<Ticket>, AppError> {
    services.change_status(&caller, &id, change).await.map(axum::Json)
}

pub async fn archive(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Json(change): Json<ArchiveChange>,
) -> Result<axum::Json<Ticket>, AppError> {
    services.archive(&caller, &id, change).await.map(axum::Json)
}

pub async fn archive_closed(
    State(services): Services,
    caller: CurrentUser,
    Params(query): Params<BoardQuery>,
) -> Result<axum::Json<ArchivedCount>, AppError> {
    services.archive_closed(&caller, &query).await.map(axum::Json)
}

pub async fn activity(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Params(query): Params<PageQuery>,
) -> Result<axum::Json<Page<TicketActivity>>, AppError> {
    let page = services
        .activity(&caller, &id, query.cursor.as_deref(), query.limit)
        .await?;
    Ok(axum::Json(page))
}
