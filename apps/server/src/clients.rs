//! Client CRUD: list/search/create/edit/view/archive/restore.
//!
//! Every query is scoped by `organization_id` taken from the session
//! (`AuthContext`), never from client input.

use axum::extract::{Path, Query, State};
use axum::Json;
use estimator_core::{parse_client_input, Client, Permission};
use serde::Deserialize;

use crate::auth::{audit_entity, AuthContext, ClientIp};
use crate::db;
use crate::error::{ApiError, HandlerResult};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListClientsQuery {
    pub search: Option<String>,
    pub include_archived: Option<bool>,
}

/// `GET /api/clients` — list clients in the caller's organization.
pub async fn list_clients(
    auth: AuthContext,
    State(state): State<AppState>,
    Query(q): Query<ListClientsQuery>,
) -> HandlerResult<Vec<Client>> {
    auth.require(Permission::ViewClients)?;
    let search = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let clients = db::list_clients(
        &state.pool,
        auth.organization_id(),
        search,
        q.include_archived.unwrap_or(false),
    )
    .await?;
    Ok(Json(clients))
}

/// `GET /api/clients/:id`
pub async fn get_client(
    auth: AuthContext,
    State(state): State<AppState>,
    Path(client_id): Path<String>,
) -> HandlerResult<Client> {
    auth.require(Permission::ViewClients)?;
    let client = db::get_client(&state.pool, auth.organization_id(), &client_id)
        .await?
        .ok_or_else(|| ApiError::not_found("client not found"))?;
    Ok(Json(client))
}

/// `POST /api/clients`
pub async fn create_client(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Json(req): Json<estimator_core::CreateClientRequest>,
) -> HandlerResult<Client> {
    auth.require(Permission::EditClients)?;
    let values = parse_client_input(&req.input).map_err(ApiError::validation)?;
    let client = db::insert_client(&state.pool, auth.organization_id(), &values).await?;
    audit_entity(
        &state,
        &auth,
        client_ip.0,
        "client_created",
        &client.id,
        None,
    )
    .await;
    Ok(Json(client))
}

/// `PATCH /api/clients/:id` — full-field edit guarded by `version`.
pub async fn update_client(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Path(client_id): Path<String>,
    Json(req): Json<estimator_core::UpdateClientRequest>,
) -> HandlerResult<Client> {
    auth.require(Permission::EditClients)?;
    let values = parse_client_input(&req.input).map_err(ApiError::validation)?;

    if db::get_client(&state.pool, auth.organization_id(), &client_id)
        .await?
        .is_none()
    {
        return Err(ApiError::not_found("client not found"));
    }
    let updated = db::update_client(
        &state.pool,
        auth.organization_id(),
        &client_id,
        req.version,
        &values,
    )
    .await?
    .ok_or_else(|| {
        ApiError::conflict("this client was changed by someone else; reload and try again")
    })?;
    audit_entity(
        &state,
        &auth,
        client_ip.0,
        "client_updated",
        &updated.id,
        Some(&format!("version={}", req.version)),
    )
    .await;
    Ok(Json(updated))
}

/// `POST /api/clients/:id/archive`
pub async fn archive_client(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Path(client_id): Path<String>,
) -> HandlerResult<Client> {
    set_archived(auth, state, client_ip, client_id, true, "client_archived").await
}

/// `POST /api/clients/:id/restore`
pub async fn restore_client(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Path(client_id): Path<String>,
) -> HandlerResult<Client> {
    set_archived(auth, state, client_ip, client_id, false, "client_restored").await
}

async fn set_archived(
    auth: AuthContext,
    state: AppState,
    client_ip: ClientIp,
    client_id: String,
    archived: bool,
    action: &'static str,
) -> HandlerResult<Client> {
    auth.require(Permission::ArchiveClients)?;
    let client = db::set_client_archived(&state.pool, auth.organization_id(), &client_id, archived)
        .await?
        .ok_or_else(|| ApiError::not_found("client not found"))?;
    audit_entity(&state, &auth, client_ip.0, action, &client.id, None).await;
    Ok(Json(client))
}
