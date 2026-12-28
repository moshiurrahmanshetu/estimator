use sqlx::mysql::MySqlPool;

use crate::ratelimit::LoginLimiter;

/// Shared state for Axum handlers.
#[derive(Clone)]
pub struct AppState {
    pub pool: MySqlPool,
    pub app_version: String,
    /// `Secure` flag on the session cookie (off only for local development).
    pub secure_cookies: bool,
    /// Session idle timeout in seconds.
    pub session_idle_secs: i64,
    /// Session absolute lifetime in seconds.
    pub session_absolute_secs: i64,
    pub login_limiter: std::sync::Arc<LoginLimiter>,
}
