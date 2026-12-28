use axum::extract::{Path, State};
use axum::Json;
use estimator_core::{hash_password, validate_password, Permission};
use estimator_core::{validation, CreateUserRequest, UpdateUserRequest, User};

use crate::auth::{audit_login, AuthContext, ClientIp};
use crate::db;
use crate::error::{ApiError, HandlerResult};
use crate::state::AppState;

/// `GET /api/users` — list users in the caller's organization.
pub async fn list_users(
    auth: AuthContext,
    State(state): State<AppState>,
) -> HandlerResult<Vec<User>> {
    auth.require(Permission::ManageUsers)?;
    let users = db::list_users(&state.pool, auth.organization_id()).await?;
    Ok(Json(users))
}

/// `POST /api/users` — create a user in the caller's organization.
pub async fn create_user(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Json(req): Json<CreateUserRequest>,
) -> HandlerResult<User> {
    auth.require(Permission::ManageUsers)?;

    let email = validation::normalize_email(&req.email);
    if !validation::is_valid_email(&email) {
        return Err(ApiError::bad_request("invalid email address"));
    }
    let display_name = req.display_name.trim();
    if display_name.is_empty() || display_name.len() > 200 {
        return Err(ApiError::bad_request(
            "display name must be 1-200 characters",
        ));
    }
    validate_password(&req.password).map_err(ApiError::bad_request)?;

    if db::find_user_by_email(&state.pool, &email).await?.is_some() {
        return Err(ApiError::conflict("a user with this email already exists"));
    }

    let hash = hash_password(&req.password).map_err(ApiError::internal)?;
    let user = db::insert_user(
        &state.pool,
        auth.organization_id(),
        &email,
        display_name,
        &hash,
        req.role,
    )
    .await?;

    audit_login(
        &state,
        Some(auth.organization_id()),
        Some(&auth.user.id),
        "user_created",
        Some(&user.id),
        client_ip.0,
        Some(&format!("role={}", req.role.as_str())),
    )
    .await;
    Ok(Json(user))
}

/// `PATCH /api/users/:id` — role, enable/disable, admin password reset.
/// The target is always resolved within the caller's organization.
pub async fn update_user(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Path(user_id): Path<String>,
    Json(req): Json<UpdateUserRequest>,
) -> HandlerResult<User> {
    auth.require(Permission::ManageUsers)?;

    let target = db::find_user_in_org(&state.pool, auth.organization_id(), &user_id)
        .await?
        .ok_or_else(|| ApiError::not_found("user not found"))?;

    // Last-active-Company-Admin protection.
    let demotes_admin = req
        .role
        .map(|r| r != estimator_core::Role::CompanyAdmin)
        .unwrap_or(false)
        && target.user.role == estimator_core::Role::CompanyAdmin;
    let disables_admin =
        req.is_active == Some(false) && target.user.role == estimator_core::Role::CompanyAdmin;
    if (demotes_admin || disables_admin) && target.is_active() {
        let admins = db::count_active_company_admins(&state.pool, auth.organization_id()).await?;
        if admins <= 1 {
            return Err(ApiError::conflict(
                "cannot demote or disable the last active Company Admin",
            ));
        }
    }

    if let Some(pw) = &req.new_password {
        validate_password(pw).map_err(ApiError::bad_request)?;
        let hash = hash_password(pw).map_err(ApiError::internal)?;
        db::update_user_password(&state.pool, auth.organization_id(), &user_id, &hash).await?;
    }

    db::update_user_role_active(
        &state.pool,
        auth.organization_id(),
        &user_id,
        req.role,
        req.is_active,
    )
    .await?;

    let mut detail_parts: Vec<String> = Vec::new();
    if let Some(r) = req.role {
        detail_parts.push(format!("role={}", r.as_str()));
    }
    if let Some(a) = req.is_active {
        detail_parts.push(format!("is_active={a}"));
    }
    if req.new_password.is_some() {
        detail_parts.push("password_reset".to_owned());
    }
    let detail = if detail_parts.is_empty() {
        None
    } else {
        Some(detail_parts.join(","))
    };

    // Disabling a user or changing their password ends their sessions.
    if req.is_active == Some(false) || req.new_password.is_some() {
        db::revoke_user_sessions(&state.pool, &user_id, None, estimator_core::now_unix()).await?;
    }

    audit_login(
        &state,
        Some(auth.organization_id()),
        Some(&auth.user.id),
        "user_updated",
        Some(&user_id),
        client_ip.0,
        detail.as_deref(),
    )
    .await;

    let updated = db::find_user_in_org(&state.pool, auth.organization_id(), &user_id)
        .await?
        .ok_or_else(|| ApiError::not_found("user not found"))?;
    Ok(Json(updated.user))
}
