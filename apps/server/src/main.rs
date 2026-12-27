//! Axum web server for the estimator product.
//!
//! Phase 1 exposes a single endpoint, `GET /api/health`, which reports the
//! system status and probes the MySQL database. Database failures are reported
//! as HTTP 503 with a structured error body; the server never crashes on a
//! database outage.

mod error;
mod state;

use std::net::SocketAddr;

use axum::{routing::get, Router};
use estimator_core::{DatabaseEngine, Platform, SystemStatus};
use sqlx::mysql::MySqlPoolOptions;
use state::AppState;
use tracing_subscriber::EnvFilter;

use crate::error::AppResult;

/// Migrations embedded at compile time from `migrations/mysql/`.
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations/mysql");

#[tokio::main]
async fn main() -> AppResult<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let database_url = std::env::var("DATABASE_URL").map_err(|_| {
        error::AppError::Config("DATABASE_URL is not set; see .env.example".to_owned())
    })?;
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);

    let pool = MySqlPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect(&database_url)
        .await
        .map_err(|e| error::AppError::Database(e.to_string()))?;

    MIGRATOR.run(&pool).await.map_err(|e| {
        error::AppError::Migration(format!("failed to apply MySQL migrations: {e}"))
    })?;
    tracing::info!("database migrations applied");

    let state = AppState {
        pool,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
    };

    let app = Router::new()
        .route("/api/health", get(health))
        .with_state(state);

    let addr = SocketAddr::new(
        host.parse()
            .map_err(|_| error::AppError::Config("HOST is not a valid IP address".to_owned()))?,
        port,
    );
    tracing::info!(%addr, "estimator server listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

/// `GET /api/health` — returns [`SystemStatus`] or 503 when the database is
/// unreachable or the schema cannot be read.
async fn health(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> Result<
    axum::Json<SystemStatus>,
    (
        axum::http::StatusCode,
        axum::Json<estimator_core::HealthError>,
    ),
> {
    match load_status(&state).await {
        Ok(status) => Ok(axum::Json(status)),
        Err(message) => Err((
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(estimator_core::HealthError {
                error: "database_unavailable".to_owned(),
                message,
            }),
        )),
    }
}

/// Probe the database and assemble the status payload.
async fn load_status(state: &AppState) -> Result<SystemStatus, String> {
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT meta_key, meta_value FROM app_meta ORDER BY meta_key",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| format!("database query failed: {e}"))?;

    let schema_version = estimator_core::schema_version_from_rows(
        rows.iter().map(|(k, v)| (k.as_str(), v.as_str())),
    );

    Ok(SystemStatus {
        app_version: state.app_version.clone(),
        core_version: estimator_core::CORE_VERSION.to_owned(),
        platform: Platform::Web,
        database_engine: DatabaseEngine::MySql,
        connection_state: estimator_core::ConnectionState::Connected,
        schema_version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use sqlx::mysql::MySqlPoolOptions;
    use tower::ServiceExt;

    fn test_database_url() -> String {
        std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "mysql://estimator:estimator@127.0.0.1:3307/estimator".to_owned())
    }

    async fn test_pool(url: &str) -> sqlx::mysql::MySqlPool {
        let pool = MySqlPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(std::time::Duration::from_secs(5))
            .connect(url)
            .await
            .expect("test database must be reachable");
        MIGRATOR.run(&pool).await.expect("migrations apply");
        pool
    }

    fn state(pool: sqlx::mysql::MySqlPool) -> AppState {
        AppState {
            pool,
            app_version: "0.0.0-test".to_owned(),
        }
    }

    async fn call_health(state: AppState) -> (axum::http::StatusCode, serde_json::Value) {
        let app = Router::new()
            .route("/api/health", get(health))
            .with_state(state);
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn health_returns_status_when_database_is_up() {
        let pool = test_pool(&test_database_url()).await;
        let (status, body) = call_health(state(pool)).await;
        assert_eq!(status, axum::http::StatusCode::OK);
        assert_eq!(body["platform"], "web");
        assert_eq!(body["database_engine"], "mysql");
        assert_eq!(body["connection_state"], "connected");
        assert_eq!(body["schema_version"], "1");
        assert!(body["app_version"].is_string());
        assert!(body["core_version"].is_string());
    }

    #[tokio::test]
    async fn health_returns_503_when_database_is_down() {
        // Port 1 is never a MySQL listener, so the pool fails on first use.
        let pool = MySqlPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(std::time::Duration::from_secs(5))
            .connect_lazy("mysql://estimator:estimator@127.0.0.1:1/estimator")
            .unwrap();
        let (status, body) = call_health(state(pool)).await;
        assert_eq!(status, axum::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"], "database_unavailable");
        assert!(body["message"].as_str().unwrap().contains("database"));
    }
}
