//! Tauri desktop backend for the estimator product.
//!
//! Phase 2 adds authentication: first-run organization setup, in-memory
//! sessions (closing the app logs out), role/permission enforcement and a
//! one-time recovery key for offline password reset. Everything works
//! offline against a local SQLite database in the OS app-data directory.

use std::path::PathBuf;
use std::sync::Mutex;

use estimator_core::{ConnectionState, DatabaseEngine, Platform, SessionInfo, SystemStatus};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use tauri::Manager;

/// Migrations embedded at compile time from `migrations/sqlite/`.
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../../migrations/sqlite");

/// Shared state managed by Tauri.
pub struct AppState {
    pub pool: SqlitePool,
    pub app_version: String,
    /// The logged-in session. Lives only in process memory — closing the app
    /// logs the user out, as required for the offline desktop deployment.
    pub session: Mutex<Option<SessionInfo>>,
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
        .create_if_missing(true)
        .foreign_keys(true);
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

pub mod commands;
pub mod db;
pub mod startup;

/// Build the Tauri application.
pub fn run() {
    // Startup must never fail silently: log to startup.log, show a native
    // error dialog on failure, and clear stale WebView2 locks first.
    startup::install_panic_hook();
    let killed = startup::cleanup_orphaned_webview_processes();
    if killed > 0 {
        startup::log_startup(&format!(
            "terminated {killed} orphaned WebView2 process(es) from a previous run"
        ));
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second launch focuses the existing window instead of
            // panicking inside WebView2 setup.
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| DesktopError::AppDataDir(e.to_string()))?;
            std::fs::create_dir_all(&app_data_dir)?;
            let db_path = database_path(&app_data_dir);

            let pool = match tauri::async_runtime::block_on(open_database(&db_path)) {
                Ok(pool) => pool,
                Err(e) => startup::fatal_startup_error("The local database could not be opened", e),
            };
            app.manage(AppState {
                pool,
                app_version: env!("CARGO_PKG_VERSION").to_owned(),
                session: Mutex::new(None),
            });

            // The main window is created here (not via tauri.conf.json) so a
            // WebView2 failure becomes a handled error instead of a panic.
            if let Err(e) = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("Estimator")
            .inner_size(1280.0, 800.0)
            .resizable(true)
            .build()
            {
                startup::fatal_startup_error("The application window could not be created", e);
            }

            tracing::info!(path = %db_path.display(), "database ready");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system_status,
            commands::auth_state,
            commands::setup_organization,
            commands::login,
            commands::logout,
            commands::change_own_password,
            commands::reset_password_with_recovery_key,
            commands::list_users,
            commands::create_user,
            commands::update_user,
            commands::get_organization,
            commands::update_organization,
            commands::list_clients,
            commands::get_client,
            commands::create_client,
            commands::update_client,
            commands::archive_client,
            commands::restore_client,
            commands::list_projects,
            commands::get_project,
            commands::create_project,
            commands::update_project,
            commands::archive_project,
            commands::restore_project,
            commands::dashboard,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            startup::fatal_startup_error("The application failed to start", e);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state(pool: SqlitePool) -> AppState {
        AppState {
            pool,
            app_version: "test".to_owned(),
            session: Mutex::new(None),
        }
    }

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
        assert_eq!(status.schema_version.as_deref(), Some("3"));

        let state = test_state(pool.clone());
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

    #[tokio::test]
    async fn sqlite_auth_tables_exist_after_migration() {
        let dir = tempfile::tempdir().unwrap();
        let pool = open_database(&database_path(dir.path())).await.unwrap();
        for table in [
            "organizations",
            "users",
            "sessions",
            "audit_log",
            "clients",
            "projects",
        ] {
            let count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
            )
            .bind(table)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(count, 1, "missing table {table}");
        }
        pool.close().await;
    }

    #[tokio::test]
    async fn organization_scoping_isolates_rows() {
        let dir = tempfile::tempdir().unwrap();
        let pool = open_database(&database_path(dir.path())).await.unwrap();
        let now = estimator_core::now_unix();
        for org in ["org-a", "org-b"] {
            sqlx::query(
                "INSERT INTO organizations (id, name, created_at, updated_at) VALUES (?, ?, ?, ?)",
            )
            .bind(org)
            .bind(org)
            .bind(now)
            .bind(now)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO users (id, organization_id, email, display_name, password_hash, role, is_active, created_at, updated_at)
                 VALUES (?, ?, ?, ?, 'x', 'viewer', 1, ?, ?)",
            )
            .bind(format!("user-{org}"))
            .bind(org)
            .bind(format!("{org}@example.com"))
            .bind("User")
            .bind(now)
            .bind(now)
            .execute(&pool)
            .await
            .unwrap();
        }
        // A query scoped to org A must not see org B's user even by id guess.
        let found = db::find_user_in_org(&pool, "org-a", "user-org-b")
            .await
            .unwrap();
        assert!(found.is_none());
        let users = db::list_users(&pool, "org-a").await.unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].organization_id, "org-a");
        let org_b = db::get_organization(&pool, "org-b").await.unwrap().unwrap();
        assert_eq!(org_b.id, "org-b");
        pool.close().await;
    }
    /// Phase 1 -> Phase 2 upgrade on SQLite: a database at schema version 1
    /// must migrate to 2 and keep its data.
    #[tokio::test]
    async fn sqlite_0001_to_0002_upgrade_preserves_data() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = database_path(dir.path());

        // Build a Phase-1-shaped database manually (v1 migration + bookkeeping).
        {
            let options = SqliteConnectOptions::new()
                .filename(&db_path)
                .create_if_missing(true);
            let pool = SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(options)
                .await
                .unwrap();
            let mig1 = MIGRATOR.iter().find(|m| m.version == 1).unwrap().clone();
            for stmt in mig1.sql.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                sqlx::query(stmt).execute(&pool).await.unwrap();
            }
            sqlx::query("INSERT INTO app_meta (meta_key, meta_value) VALUES ('marker', 'keep-me')")
                .execute(&pool)
                .await
                .unwrap();
            sqlx::query(
                "CREATE TABLE IF NOT EXISTS _sqlx_migrations (
                    version BIGINT PRIMARY KEY,
                    description TEXT NOT NULL,
                    installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                    success BOOLEAN NOT NULL,
                    checksum BLOB NOT NULL,
                    execution_time BIGINT NOT NULL
                )",
            )
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
                 VALUES (1, ?, TRUE, ?, 0)",
            )
            .bind(mig1.description.as_ref())
            .bind(mig1.checksum.as_ref())
            .execute(&pool)
            .await
            .unwrap();
            pool.close().await;
        }

        // Normal startup path applies 0002 and 0003.
        let pool = open_database(&db_path).await.unwrap();
        let v: String =
            sqlx::query_scalar("SELECT meta_value FROM app_meta WHERE meta_key = 'schema_version'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(v, "3");
        let marker: String =
            sqlx::query_scalar("SELECT meta_value FROM app_meta WHERE meta_key = 'marker'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(marker, "keep-me");
        for table in [
            "organizations",
            "users",
            "sessions",
            "audit_log",
            "clients",
            "projects",
        ] {
            let n: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
            )
            .bind(table)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(n, 1, "missing table {table}");
        }
        pool.close().await;
    }
}
