//! Session authentication: cookies, CSRF, expiry, rate limiting, audit.

use std::net::SocketAddr;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method};
use axum::response::{IntoResponse, Response};
use axum::Json;
use estimator_core::{
    generate_csrf_token, generate_session_token, hash_password, hash_session_token, now_unix,
    validate_password, verify_password, Organization, SessionInfo, User,
};

use crate::db;
use crate::error::{ApiError, HandlerResult};
use crate::state::AppState;

pub const SESSION_COOKIE: &str = "estimator_session";
pub const CSRF_HEADER: &str = "x-csrf-token";

/// Authenticated principal extracted from the session cookie.
/// `organization_id` always comes from the session row — never client input.
#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user: User,
    pub organization: Organization,
    pub session_id: String,
    pub csrf_token: String,
}

impl AuthContext {
    pub fn organization_id(&self) -> &str {
        &self.user.organization_id
    }

    pub fn require(&self, permission: estimator_core::Permission) -> Result<(), ApiError> {
        if self.user.role.can(permission) {
            Ok(())
        } else {
            Err(ApiError::forbidden("insufficient permissions"))
        }
    }
}

/// Optional client IP for audit logging (absent in tests / non-TCP setups).
#[derive(Debug, Clone, Default)]
pub struct ClientIp(pub Option<SocketAddr>);

impl axum::extract::FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Ok(ClientIp(
            parts
                .extensions
                .get::<axum::extract::ConnectInfo<SocketAddr>>()
                .map(|c| c.0),
        ))
    }
}

impl FromRequestParts<AppState> for AuthContext {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let token = extract_cookie(&parts.headers, SESSION_COOKIE)
            .ok_or_else(|| ApiError::unauthorized("authentication required"))?;
        let token_hash = hash_session_token(&token);
        let record = db::find_session_by_token_hash(&state.pool, &token_hash)
            .await?
            .ok_or_else(|| ApiError::unauthorized("session not found"))?;

        let now = now_unix();
        let idle_limit = state.session_idle_secs;
        let expired = record.revoked_at.is_some()
            || record.expires_at <= now
            || record.last_activity_at + idle_limit <= now;
        if expired {
            db::revoke_session(&state.pool, &record.session_id, now).await?;
            return Err(ApiError::unauthorized("session expired"));
        }
        if !record.user.is_active() {
            return Err(ApiError::unauthorized("account disabled"));
        }

        // CSRF: unsafe methods must echo the session's synchronizer token.
        if !matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS) {
            let provided = parts
                .headers
                .get(CSRF_HEADER)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if provided != record.csrf_token {
                return Err(ApiError::forbidden("invalid or missing CSRF token"));
            }
        }

        // Throttled activity touch (at most once per minute).
        if now - record.last_activity_at >= 60 {
            db::touch_session(&state.pool, &record.session_id, now).await?;
        }

        Ok(AuthContext {
            user: record.user.user,
            organization: record.organization,
            session_id: record.session_id,
            csrf_token: record.csrf_token,
        })
    }
}

/// Extract a named cookie value from request headers.
pub fn extract_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let header = headers.get(axum::http::header::COOKIE)?.to_str().ok()?;
    for pair in header.split(';') {
        let pair = pair.trim();
        if let Some((k, v)) = pair.split_once('=') {
            if k.trim() == name {
                return Some(v.trim().to_owned());
            }
        }
    }
    None
}

/// Build the Set-Cookie header value for the session cookie.
pub fn session_set_cookie(token: &str, max_age_secs: i64, secure: bool) -> String {
    format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{}",
        if secure { "; Secure" } else { "" }
    )
}

/// Set-Cookie that deletes the session cookie.
pub fn session_clear_cookie(secure: bool) -> String {
    format!(
        "{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{}",
        if secure { "; Secure" } else { "" }
    )
}

fn session_info(auth: &AuthContext) -> SessionInfo {
    SessionInfo {
        user: auth.user.clone(),
        organization: auth.organization.clone(),
        csrf_token: auth.csrf_token.clone(),
    }
}

/// `POST /api/auth/login`
pub async fn login(
    axum::extract::State(state): axum::extract::State<AppState>,
    client_ip: ClientIp,
    Json(req): Json<estimator_core::LoginRequest>,
) -> Result<Response, ApiError> {
    let email = estimator_core::validation::normalize_email(&req.email);
    let generic = || ApiError::unauthorized("invalid email or password");

    if state.login_limiter.is_locked(&email) {
        return Err(ApiError::too_many_requests(
            "too many failed attempts; try again later",
        ));
    }

    let record = match db::find_user_by_email(&state.pool, &email).await? {
        Some(r) => r,
        None => {
            state.login_limiter.record_failure(&email);
            audit_login(
                &state,
                None,
                None,
                "login_failed",
                None,
                client_ip.0,
                Some("unknown user"),
            )
            .await;
            return Err(generic());
        }
    };

    if !record.is_active() || !verify_password(&record.password_hash, &req.password) {
        state.login_limiter.record_failure(&email);
        audit_login(
            &state,
            Some(&record.user.organization_id),
            Some(&record.user.id),
            "login_failed",
            None,
            client_ip.0,
            Some("bad credentials"),
        )
        .await;
        return Err(generic());
    }

    state.login_limiter.record_success(&email);

    let now = now_unix();
    let token = generate_session_token();
    let csrf = generate_csrf_token();
    db::create_session(
        &state.pool,
        &db::NewSession {
            user_id: &record.user.id,
            organization_id: &record.user.organization_id,
            token_hash: &hash_session_token(&token),
            csrf_token: &csrf,
            created_at: now,
            expires_at: now + state.session_absolute_secs,
        },
    )
    .await?;

    audit_login(
        &state,
        Some(&record.user.organization_id),
        Some(&record.user.id),
        "login",
        None,
        client_ip.0,
        None,
    )
    .await;

    let organization = db::get_organization(&state.pool, &record.user.organization_id)
        .await?
        .ok_or_else(|| ApiError::internal("organization missing"))?;
    let auth = AuthContext {
        user: record.user,
        organization,
        session_id: String::new(),
        csrf_token: csrf,
    };

    let mut response = Json(session_info(&auth)).into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        session_set_cookie(&token, state.session_absolute_secs, state.secure_cookies)
            .parse()
            .map_err(|_| ApiError::internal("cookie encoding failed"))?,
    );
    Ok(response)
}

/// `POST /api/auth/logout`
pub async fn logout(
    axum::extract::State(state): axum::extract::State<AppState>,
    auth: AuthContext,
    client_ip: ClientIp,
) -> Result<Response, ApiError> {
    db::revoke_session(&state.pool, &auth.session_id, now_unix()).await?;
    audit_login(
        &state,
        Some(auth.organization_id()),
        Some(&auth.user.id),
        "logout",
        None,
        client_ip.0,
        None,
    )
    .await;
    let mut response = Json(()).into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        session_clear_cookie(state.secure_cookies)
            .parse()
            .map_err(|_| ApiError::internal("cookie encoding failed"))?,
    );
    Ok(response)
}

/// `GET /api/auth/session` — current session info or 401.
pub async fn session(auth: AuthContext) -> HandlerResult<SessionInfo> {
    Ok(Json(SessionInfo {
        user: auth.user,
        organization: auth.organization,
        csrf_token: auth.csrf_token,
    }))
}

/// `POST /api/auth/change-password`
pub async fn change_password(
    axum::extract::State(state): axum::extract::State<AppState>,
    auth: AuthContext,
    client_ip: ClientIp,
    Json(req): Json<estimator_core::ChangePasswordRequest>,
) -> HandlerResult<()> {
    auth.require(estimator_core::Permission::ChangeOwnPassword)?;
    validate_password(&req.new_password).map_err(ApiError::bad_request)?;

    let record = db::find_user_in_org(&state.pool, auth.organization_id(), &auth.user.id)
        .await?
        .ok_or_else(|| ApiError::not_found("user not found"))?;
    if !verify_password(&record.password_hash, &req.current_password) {
        return Err(ApiError::bad_request("current password is incorrect"));
    }

    let hash = hash_password(&req.new_password).map_err(ApiError::internal)?;
    db::update_user_password(&state.pool, auth.organization_id(), &auth.user.id, &hash).await?;
    // End all other sessions; keep the current one.
    db::revoke_user_sessions(
        &state.pool,
        &auth.user.id,
        Some(&auth.session_id),
        now_unix(),
    )
    .await?;

    audit_login(
        &state,
        Some(auth.organization_id()),
        Some(&auth.user.id),
        "password_changed",
        None,
        client_ip.0,
        None,
    )
    .await;
    Ok(Json(()))
}

/// Audit a create/edit/archive/restore on a company-owned entity
/// (client, project, ...). The entity id is stored in `detail`.
pub(crate) async fn audit_entity(
    state: &AppState,
    auth: &AuthContext,
    ip: Option<SocketAddr>,
    action: &str,
    entity_id: &str,
    detail: Option<&str>,
) {
    let ip_str = ip.map(|a| a.ip().to_string());
    let detail_string = match detail {
        Some(d) => format!("id={entity_id};{d}"),
        None => format!("id={entity_id}"),
    };
    let entry = db::AuditEntry {
        organization_id: Some(auth.organization_id()),
        actor_user_id: Some(&auth.user.id),
        action,
        target_user_id: None,
        detail: Some(detail_string.as_str()),
        ip_address: ip_str.as_deref(),
    };
    if let Err(e) = db::insert_audit(&state.pool, &entry).await {
        tracing::warn!(error = %e, "failed to write audit log");
    }
}

pub(crate) async fn audit_login(
    state: &AppState,
    organization_id: Option<&str>,
    actor_user_id: Option<&str>,
    action: &str,
    target_user_id: Option<&str>,
    ip: Option<SocketAddr>,
    detail: Option<&str>,
) {
    let ip_str = ip.map(|a| a.ip().to_string());
    let entry = db::AuditEntry {
        organization_id,
        actor_user_id,
        action,
        target_user_id,
        detail,
        ip_address: ip_str.as_deref(),
    };
    if let Err(e) = db::insert_audit(&state.pool, &entry).await {
        tracing::warn!(error = %e, "failed to write audit log");
    }
}
