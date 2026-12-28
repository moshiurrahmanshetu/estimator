//! Shared data-transfer types for authentication, users and organizations.
//! The TypeScript mirrors live in `frontend/src/api/types.ts`.

use serde::{Deserialize, Serialize};

use crate::permissions::Role;

/// Organization profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Organization {
    pub id: String,
    pub name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
    /// ISO 4217 currency code used for budgets (e.g. "BDT").
    pub currency_code: String,
}

/// User record as exposed to clients — never includes the password hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub organization_id: String,
    pub email: String,
    pub display_name: String,
    pub role: Role,
    pub is_active: bool,
    /// Unix epoch seconds.
    pub created_at: i64,
}

/// Everything the client needs after a successful login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub user: User,
    pub organization: Organization,
    /// CSRF synchronizer token; clients echo it in `X-CSRF-Token` on mutations.
    pub csrf_token: String,
}

/// Everything the client needs to decide between setup / login / app screens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthStateResponse {
    /// True when no organization exists yet (desktop first run).
    pub needs_setup: bool,
    /// The current session, if any.
    pub session: Option<SessionInfo>,
}

/// `POST /api/auth/login` and the desktop `login` command.
#[derive(Debug, Clone, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

/// `POST /api/auth/change-password` / desktop `change_own_password`.
#[derive(Debug, Clone, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

/// `POST /api/users` / desktop `create_user`.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateUserRequest {
    pub email: String,
    pub display_name: String,
    pub role: Role,
    pub password: String,
}

/// `PATCH /api/users/:id` / desktop `update_user`. All fields optional;
/// `new_password` performs an admin password reset.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct UpdateUserRequest {
    pub role: Option<Role>,
    pub is_active: Option<bool>,
    pub new_password: Option<String>,
}

/// `PATCH /api/org` / desktop `update_organization`.
#[derive(Debug, Clone, Deserialize)]
pub struct UpdateOrganizationRequest {
    pub name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
    /// ISO 4217 code; `None` keeps the current value.
    pub currency_code: Option<String>,
}

/// Desktop first-run setup: organization + first Company Admin in one call.
#[derive(Debug, Clone, Deserialize)]
pub struct SetupOrganizationRequest {
    pub organization_name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub admin_name: String,
    pub admin_email: String,
    pub admin_password: String,
}

/// Result of desktop setup / recovery-key password reset.
#[derive(Debug, Clone, Serialize)]
pub struct SetupResult {
    pub session: SessionInfo,
    /// Shown exactly once — only its hash is stored.
    pub recovery_key: String,
}

/// Desktop offline password reset with the recovery key.
#[derive(Debug, Clone, Deserialize)]
pub struct RecoveryResetRequest {
    pub email: String,
    pub recovery_key: String,
    pub new_password: String,
}

/// Result of a successful recovery-key reset: a fresh key is issued.
#[derive(Debug, Clone, Serialize)]
pub struct RecoveryResetResult {
    pub recovery_key: String,
}

/// Generic JSON error body returned by both deployments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiError {
    pub error: String,
    pub message: String,
    /// Per-field validation problems (only for `validation_error` responses).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<crate::domain::FieldError>>,
}

/// Validation helpers shared by both deployments.
pub mod validation {
    /// Normalize an email for storage and lookup.
    pub fn normalize_email(email: &str) -> String {
        email.trim().to_lowercase()
    }

    /// Basic email shape check (one `@`, non-empty local/domain parts).
    pub fn is_valid_email(email: &str) -> bool {
        let email = email.trim();
        if email.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return false;
        }
        let Some((local, domain)) = email.split_once('@') else {
            return false;
        };
        !local.is_empty()
            && !domain.is_empty()
            && !domain.contains('@')
            && domain.contains('.')
            && email.len() <= 320
    }

    /// Password policy: 12–256 characters.
    pub fn validate_password(password: &str) -> Result<(), String> {
        let len = password.chars().count();
        if len < 12 {
            return Err("password must be at least 12 characters".to_owned());
        }
        if len > 256 {
            return Err("password must be at most 256 characters".to_owned());
        }
        Ok(())
    }

    /// Trim-to-none helper for optional profile fields.
    pub fn clean_optional(value: Option<String>) -> Option<String> {
        value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
    }

    /// ISO 4217 currency code check: exactly three ASCII letters.
    pub fn is_valid_currency_code(code: &str) -> bool {
        code.len() == 3 && code.bytes().all(|b| b.is_ascii_alphabetic())
    }
}

#[cfg(test)]
mod tests {
    use super::validation::*;

    #[test]
    fn email_validation() {
        assert!(is_valid_email("admin@example.com"));
        assert!(!is_valid_email("no-at-sign"));
        assert!(!is_valid_email("a@b"));
        assert!(!is_valid_email("@example.com"));
        assert!(!is_valid_email("a b@example.com"));
        assert_eq!(normalize_email("  Admin@Example.COM "), "admin@example.com");
    }

    #[test]
    fn password_policy() {
        assert!(validate_password("short").is_err());
        assert!(validate_password(&"x".repeat(11)).is_err());
        assert!(validate_password(&"x".repeat(12)).is_ok());
        assert!(validate_password(&"x".repeat(256)).is_ok());
        assert!(validate_password(&"x".repeat(257)).is_err());
    }
}
