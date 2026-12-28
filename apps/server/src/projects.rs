//! Project CRUD + list: search, filters, sorting, server-side pagination.
//!
//! Every query is scoped by `organization_id` taken from the session
//! (`AuthContext`), never from client input. Money/area travel as decimal
//! strings and are stored via DECIMAL(18,2) — no floating point.

use axum::extract::{Path, Query, State};
use axum::Json;
use estimator_core::{parse_project_input, FieldError, ListProjectsRequest, Permission, Project};

use crate::auth::{audit_entity, AuthContext, ClientIp};
use crate::db;
use crate::error::{ApiError, HandlerResult};
use crate::state::AppState;

const MAX_PAGE_SIZE: i64 = 100;

/// `GET /api/projects` — paginated, filterable project list.
pub async fn list_projects(
    auth: AuthContext,
    State(state): State<AppState>,
    Query(req): Query<ListProjectsRequest>,
) -> HandlerResult<estimator_core::ProjectListResponse> {
    auth.require(Permission::ViewProjects)?;

    let page = req.page.unwrap_or(1).max(1);
    let page_size = req.page_size.unwrap_or(20).clamp(1, MAX_PAGE_SIZE);
    let sort_column = db::project_sort_column(req.sort.as_deref());
    // Default: most recent first; explicit "asc" flips it.
    let descending = match req.order.as_deref() {
        Some("asc") => false,
        Some("desc") => true,
        _ => true,
    };

    let search = req
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let (items, total) = db::list_projects(
        &state.pool,
        auth.organization_id(),
        search,
        req.status,
        req.project_type,
        req.include_archived.unwrap_or(false),
        sort_column,
        descending,
        page,
        page_size,
    )
    .await?;

    Ok(Json(estimator_core::ProjectListResponse {
        items,
        total,
        page,
        page_size,
    }))
}

/// `GET /api/projects/:id`
pub async fn get_project(
    auth: AuthContext,
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> HandlerResult<Project> {
    auth.require(Permission::ViewProjects)?;
    let project = db::get_project(&state.pool, auth.organization_id(), &project_id)
        .await?
        .ok_or_else(|| ApiError::not_found("project not found"))?;
    Ok(Json(project))
}

/// `POST /api/projects`
pub async fn create_project(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Json(req): Json<estimator_core::CreateProjectRequest>,
) -> HandlerResult<Project> {
    auth.require(Permission::EditProjects)?;
    let values = parse_project_input(&req.input).map_err(ApiError::validation)?;
    check_client_in_org(&state, &auth, values.client_id.as_deref()).await?;
    if db::project_code_taken(&state.pool, auth.organization_id(), &values.code, None).await? {
        return Err(ApiError::conflict(
            "a project with this code already exists",
        ));
    }
    let project = db::insert_project(&state.pool, auth.organization_id(), &values).await?;
    audit_entity(
        &state,
        &auth,
        client_ip.0,
        "project_created",
        &project.id,
        Some(&format!("code={}", project.code)),
    )
    .await;
    Ok(Json(project))
}

/// `PATCH /api/projects/:id` — full-field edit guarded by `version`.
pub async fn update_project(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Path(project_id): Path<String>,
    Json(req): Json<estimator_core::UpdateProjectRequest>,
) -> HandlerResult<Project> {
    auth.require(Permission::EditProjects)?;
    let values = parse_project_input(&req.input).map_err(ApiError::validation)?;
    check_client_in_org(&state, &auth, values.client_id.as_deref()).await?;

    if db::get_project(&state.pool, auth.organization_id(), &project_id)
        .await?
        .is_none()
    {
        return Err(ApiError::not_found("project not found"));
    }
    if db::project_code_taken(
        &state.pool,
        auth.organization_id(),
        &values.code,
        Some(&project_id),
    )
    .await?
    {
        return Err(ApiError::conflict(
            "a project with this code already exists",
        ));
    }
    let updated = db::update_project(
        &state.pool,
        auth.organization_id(),
        &project_id,
        req.version,
        &values,
    )
    .await?
    .ok_or_else(|| {
        ApiError::conflict("this project was changed by someone else; reload and try again")
    })?;
    audit_entity(
        &state,
        &auth,
        client_ip.0,
        "project_updated",
        &updated.id,
        Some(&format!("code={};version={}", updated.code, req.version)),
    )
    .await;
    Ok(Json(updated))
}

/// `POST /api/projects/:id/archive`
pub async fn archive_project(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Path(project_id): Path<String>,
) -> HandlerResult<Project> {
    set_archived(auth, state, client_ip, project_id, true, "project_archived").await
}

/// `POST /api/projects/:id/restore`
pub async fn restore_project(
    auth: AuthContext,
    State(state): State<AppState>,
    client_ip: ClientIp,
    Path(project_id): Path<String>,
) -> HandlerResult<Project> {
    set_archived(
        auth,
        state,
        client_ip,
        project_id,
        false,
        "project_restored",
    )
    .await
}

async fn set_archived(
    auth: AuthContext,
    state: AppState,
    client_ip: ClientIp,
    project_id: String,
    archived: bool,
    action: &'static str,
) -> HandlerResult<Project> {
    auth.require(Permission::ArchiveProjects)?;
    let project =
        db::set_project_archived(&state.pool, auth.organization_id(), &project_id, archived)
            .await?
            .ok_or_else(|| ApiError::not_found("project not found"))?;
    audit_entity(&state, &auth, client_ip.0, action, &project.id, None).await;
    Ok(Json(project))
}

/// A project's client must belong to the caller's organization.
async fn check_client_in_org(
    state: &AppState,
    auth: &AuthContext,
    client_id: Option<&str>,
) -> Result<(), ApiError> {
    if let Some(id) = client_id {
        if !db::client_in_org(&state.pool, auth.organization_id(), id).await? {
            return Err(ApiError::validation(vec![FieldError {
                field: "client_id".to_owned(),
                message: "client does not belong to this organization".to_owned(),
            }]));
        }
    }
    Ok(())
}
