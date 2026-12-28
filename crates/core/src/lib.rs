//! Pure Rust core shared by the web server and the desktop app.
//!
//! This crate contains only data types and constants. It must never depend on
//! a database driver, HTTP framework, UI toolkit, or the network.

use serde::{Deserialize, Serialize};

pub mod domain;
pub mod permissions;
pub mod security;
pub mod types;

pub use permissions::{Permission, Role};
pub use security::{
    generate_csrf_token, generate_recovery_key, generate_session_token, hash_password,
    hash_recovery_key, hash_session_token, new_id, normalize_recovery_key, now_unix,
    verify_password,
};
pub use types::validation::{clean_optional, is_valid_email, normalize_email, validate_password};
pub use domain::{
    format_scaled_decimal, is_valid_iso_date, parse_client_input, parse_project_input,
    parse_scaled_decimal, AreaUnit, Client, ClientInput, ClientValues, CommandError,
    CreateClientRequest, CreateProjectRequest, DashboardSummary, FieldError, ListProjectsRequest,
    Project, ProjectInput, ProjectListResponse, ProjectStatus, ProjectType, ProjectValues,
    UpdateClientRequest, UpdateProjectRequest, DECIMAL_SCALE,
};
pub use types::{
    validation, ApiError, AuthStateResponse, ChangePasswordRequest, CreateUserRequest,
    LoginRequest, Organization, RecoveryResetRequest, RecoveryResetResult, SessionInfo,
    SetupOrganizationRequest, SetupResult, UpdateOrganizationRequest, UpdateUserRequest, User,
};

/// Semver version of this core crate, exposed to clients via status responses.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Which deployment is serving the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Web,
    Desktop,
}

impl Platform {
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Web => "web",
            Platform::Desktop => "desktop",
        }
    }
}

/// Database engine backing the deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseEngine {
    MySql,
    Sqlite,
}

impl DatabaseEngine {
    pub fn as_str(self) -> &'static str {
        match self {
            DatabaseEngine::MySql => "mysql",
            DatabaseEngine::Sqlite => "sqlite",
        }
    }
}

/// Result of probing the database connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionState {
    Connected,
    Disconnected,
}

/// Response returned by `GET /api/health` (web) and the Tauri `system_status`
/// command (desktop). The TypeScript mirror lives in `frontend/src/api/types.ts`
/// and is kept in sync by a drift test.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemStatus {
    /// Version of the running application binary.
    pub app_version: String,
    /// Version of `estimator-core`.
    pub core_version: String,
    /// Deployment platform.
    pub platform: Platform,
    /// Database engine in use.
    pub database_engine: DatabaseEngine,
    /// Whether the database answered the probe.
    pub connection_state: ConnectionState,
    /// Schema version recorded in `app_meta` (`schema_version` key).
    pub schema_version: Option<String>,
}

/// Error body returned with HTTP 503 when the database is unreachable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthError {
    pub error: String,
    pub message: String,
}

/// Read the schema version from an `app_meta` row set.
///
/// `rows` are `(meta_key, meta_value)` pairs as returned by
/// `SELECT meta_key, meta_value FROM app_meta`.
pub fn schema_version_from_rows<'a>(
    rows: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Option<String> {
    rows.into_iter()
        .find(|(key, _)| *key == "schema_version")
        .map(|(_, value)| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_serializes_lowercase() {
        assert_eq!(serde_json::to_string(&Platform::Web).unwrap(), "\"web\"");
        assert_eq!(
            serde_json::to_string(&DatabaseEngine::Sqlite).unwrap(),
            "\"sqlite\""
        );
        assert_eq!(
            serde_json::to_string(&ConnectionState::Connected).unwrap(),
            "\"connected\""
        );
    }

    #[test]
    fn schema_version_lookup() {
        let rows = [("other", "x"), ("schema_version", "3")];
        assert_eq!(
            schema_version_from_rows(rows.iter().map(|(k, v)| (*k, *v))),
            Some("3".to_owned())
        );
        assert_eq!(schema_version_from_rows(std::iter::empty()), None);
    }

    #[test]
    fn status_round_trips_json() {
        let status = SystemStatus {
            app_version: "0.1.0".to_owned(),
            core_version: CORE_VERSION.to_owned(),
            platform: Platform::Desktop,
            database_engine: DatabaseEngine::Sqlite,
            connection_state: ConnectionState::Connected,
            schema_version: Some("1".to_owned()),
        };
        let json = serde_json::to_string(&status).unwrap();
        let back: SystemStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(status, back);
    }
}
