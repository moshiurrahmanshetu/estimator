use axum::extract::State;
use axum::Json;
use estimator_core::{validation, Organization, Permission, UpdateOrganizationRequest};

use crate::auth::{audit_login, AuthContext, ClientIp};
use crate::db;
use crate::error::{ApiError, HandlerResult};
use crate::state::AppState;

/// `GET /api/org` — the caller's own organization (any authenticated user).
pub async fn get_organization(
    auth: AuthContext,
    State(state): State<AppState>,
) -> HandlerResult<Organization> {
    let org = db::get_organization(&state.pool, auth.organization_id())
        .await?
        .ok_or_else(|| ApiError::not_found("organization not found"))?;
    Ok(Json(org))
}

/// `PATCH /api/org` — update organization profile (Company Admin only).
pub async fn update_organization(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Json(req): Json<UpdateOrganizationRequest>,
) -> HandlerResult<Organization> {
    auth.require(Permission::ManageOrganization)?;

    let name = req.name.trim();
    if name.is_empty() || name.len() > 200 {
        return Err(ApiError::bad_request(
            "organization name must be 1-200 characters",
        ));
    }
    let address = validation::clean_optional(req.address);
    let phone = validation::clean_optional(req.phone);
    if address.as_deref().map_or(0, |a| a.len()) > 500
        || phone.as_deref().map_or(0, |p| p.len()) > 50
    {
        return Err(ApiError::bad_request("address or phone too long"));
    }

    db::update_organization(
        &state.pool,
        auth.organization_id(),
        name,
        address.as_deref(),
        phone.as_deref(),
    )
    .await?;

    audit_login(
        &state,
        Some(auth.organization_id()),
        Some(&auth.user.id),
        "org_updated",
        None,
        client_ip.0,
        None,
    )
    .await;

    let org = db::get_organization(&state.pool, auth.organization_id())
        .await?
        .ok_or_else(|| ApiError::not_found("organization not found"))?;
    Ok(Json(org))
}
