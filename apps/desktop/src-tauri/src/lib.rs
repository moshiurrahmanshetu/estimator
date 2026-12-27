//! Tauri desktop backend for the estimator product.
//!
//! Phase 1 exposes a single command, `system_status`, equivalent to the web
//! server's `GET /api/health`. The SQLite database lives in the OS app-data
//! directory and is created/migrated on first run. Everything works offline.

use std::path::PathBuf;

use estimator_core::{ConnectionState, DatabaseEngine, Platform, SystemStatus};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use tauri::Manager;

/// Migrations embedded at compile time from `migrations/sqlite/`.
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../../migrations/sqlite");

/// Shared state managed by Tauri.
pub struct AppState {
    pub pool: SqlitePool,
    pub app_version: String,
}

/// Errors surfaced to the frontend as command failures.
#[derive(Debug, thiserror::Error)]
pub enum DesktopError {
    #[error("could not resolve app data directory: {0}")]
    AppDataDir(String),
    #[error("could not create app data directory: {0}")]
    Io(#[from] std::io::Error),
    #[error("database error: {0}")]
    Database(String),
    #[error("migration error: {0}")]
    Migration(String),
}

impl From<sqlx::Error> for DesktopError {
    fn from(e: sqlx::Error) -> Self {
        DesktopError::Database(e.to_string())
    }
}

/// Path of the SQLite database file inside the OS app-data directory.
pub fn database_path(app_data_dir: &std::path::Path) -> PathBuf {
    app_data_dir.join("estimator.db")
}

/// Open (creating if needed) the SQLite pool and apply migrations.
pub async fn open_database(path: &std::path::Path) -> Result<SqlitePool, DesktopError> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await?;
    MIGRATOR
        .run(&pool)
        .await
        .map_err(|e| DesktopError::Migration(format!("failed to apply SQLite migrations: {e}")))?;
    Ok(pool)
}

/// Probe the database and assemble the status payload.
pub async fn load_status(state: &AppState) -> Result<SystemStatus, String> {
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
        platform: Platform::Desktop,
        database_engine: DatabaseEngine::Sqlite,
        connection_state: ConnectionState::Connected,
        schema_version,
    })
}

/// Tauri command equivalent of the web `/api/health` endpoint.
#[tauri::command]
pub async fn system_status(
    state: tauri::State<'_, AppState>,
) -> Result<SystemStatus, String> {
    load_status(&state).await
}

/// Build the Tauri application.
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| DesktopError::AppDataDir(e.to_string()))?;
            std::fs::create_dir_all(&app_data_dir)?;
            let db_path = database_path(&app_data_dir);

            let pool = tauri::async_runtime::block_on(open_database(&db_path))?;
            app.manage(AppState {
                pool,
                app_version: env!("CARGO_PKG_VERSION").to_owned(),
            });
            tracing::info!(path = %db_path.display(), "database ready");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![system_status])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("error while running tauri application: {e}");
            std::process::exit(1);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sqlite_first_run_creates_database_and_migrates() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = database_path(dir.path());

        // First run: file does not exist yet.
        assert!(!db_path.exists());
        let pool = open_database(&db_path).await.unwrap();
        assert!(db_path.exists());

        let rows = sqlx::query_as::<_, (String, String)>(
            "SELECT meta_key, meta_value FROM app_meta ORDER BY meta_key",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let status = SystemStatus {
            app_version: "test".to_owned(),
            core_version: estimator_core::CORE_VERSION.to_owned(),
            platform: Platform::Desktop,
            database_engine: DatabaseEngine::Sqlite,
            connection_state: ConnectionState::Connected,
            schema_version: estimator_core::schema_version_from_rows(
                rows.iter().map(|(k, v)| (k.as_str(), v.as_str())),
            ),
        };
        assert_eq!(status.schema_version.as_deref(), Some("1"));

        let state = AppState {
            pool: pool.clone(),
            app_version: "test".to_owned(),
        };
        let loaded = load_status(&state).await.unwrap();
        assert_eq!(loaded.platform, Platform::Desktop);
        assert_eq!(loaded.database_engine, DatabaseEngine::Sqlite);
        assert_eq!(loaded.connection_state, ConnectionState::Connected);

        pool.close().await;

        // Second run reuses the same file and migration is idempotent.
        let pool2 = open_database(&db_path).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM app_meta")
            .fetch_one(&pool2)
            .await
            .unwrap();
        assert_eq!(count, 1);
        pool2.close().await;
    }
}
