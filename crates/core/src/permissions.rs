//! User roles and the permission rules enforced by both deployments.
//!
//! These rules are the single source of truth: the Axum server and the Tauri
//! commands must call [`Role::can`] (or the helpers below) before performing
//! any privileged action. The UI may hide controls, but enforcement lives here.

use serde::{Deserialize, Serialize};

/// Organization role assigned to a user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    CompanyAdmin,
    Engineer,
    Estimator,
    Accountant,
    ProjectManager,
    Viewer,
}

impl Role {
    /// Stable string form used in APIs and the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::CompanyAdmin => "company_admin",
            Role::Engineer => "engineer",
            Role::Estimator => "estimator",
            Role::Accountant => "accountant",
            Role::ProjectManager => "project_manager",
            Role::Viewer => "viewer",
        }
    }

    /// Parse the database/API string form. Returns `None` for unknown values.
    pub fn parse(value: &str) -> Option<Role> {
        match value {
            "company_admin" => Some(Role::CompanyAdmin),
            "engineer" => Some(Role::Engineer),
            "estimator" => Some(Role::Estimator),
            "accountant" => Some(Role::Accountant),
            "project_manager" => Some(Role::ProjectManager),
            "viewer" => Some(Role::Viewer),
            _ => None,
        }
    }

    /// Whether this role holds the given permission.
    ///
    /// Phase 2 rules:
    /// - every authenticated user may view the app and change their own password
    /// - only Company Admin manages users and organization details
    pub fn can(self, permission: Permission) -> bool {
        match permission {
            Permission::ViewApp | Permission::ChangeOwnPassword => true,
            Permission::ManageUsers | Permission::ManageOrganization => {
                matches!(self, Role::CompanyAdmin)
            }
        }
    }
}

/// Permissions checked by [`Role::can`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// Any authenticated user may use the application shell.
    ViewApp,
    /// Manage organization users (list, create, role, enable/disable, reset).
    ManageUsers,
    /// View and edit organization profile details.
    ManageOrganization,
    /// Change the caller's own password.
    ChangeOwnPassword,
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_ROLES: [Role; 6] = [
        Role::CompanyAdmin,
        Role::Engineer,
        Role::Estimator,
        Role::Accountant,
        Role::ProjectManager,
        Role::Viewer,
    ];

    #[test]
    fn role_string_round_trip() {
        for role in ALL_ROLES {
            assert_eq!(Role::parse(role.as_str()), Some(role));
        }
        assert_eq!(Role::parse("super_admin"), None);
        assert_eq!(Role::parse(""), None);
    }

    #[test]
    fn permission_matrix() {
        // Every role can use the app and change their own password.
        for role in ALL_ROLES {
            assert!(role.can(Permission::ViewApp), "{role:?} view app");
            assert!(
                role.can(Permission::ChangeOwnPassword),
                "{role:?} change own password"
            );
        }
        // Only Company Admin manages users and organization details.
        for role in ALL_ROLES {
            let expected = matches!(role, Role::CompanyAdmin);
            assert_eq!(
                role.can(Permission::ManageUsers),
                expected,
                "{role:?} users"
            );
            assert_eq!(
                role.can(Permission::ManageOrganization),
                expected,
                "{role:?} org"
            );
        }
    }
}
