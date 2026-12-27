use estimator_core::SystemStatus;

use crate::{load_status, AppState};

/// Tauri command equivalent of the web `/api/health` endpoint.
#[tauri::command]
pub async fn system_status(state: tauri::State<'_, AppState>) -> Result<SystemStatus, String> {
    load_status(&state).await
}
