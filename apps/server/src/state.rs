use sqlx::mysql::MySqlPool;

/// Shared state for Axum handlers.
#[derive(Clone)]
pub struct AppState {
    pub pool: MySqlPool,
    pub app_version: String,
}
