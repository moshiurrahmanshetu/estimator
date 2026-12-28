//! `GET /api/dashboard` — organization summary aggregates.

use axum::extract::State;
use axum::Json;
use estimator_core::{DashboardSummary, Permission};

use crate::auth::AuthContext;
use crate::db;
use crate::error::HandlerResult;
use crate::state::AppState;

/// `GET /api/dashboard`
pub async fn dashboard(
    auth: AuthContext,
    State(state): State<AppState>,
) -> HandlerResult<DashboardSummary> {
    auth.require(Permission::ViewDashboard)?;
    let summary = db::dashboard_summary(&state.pool, auth.organization_id()).await?;
    Ok(Json(summary))
}
