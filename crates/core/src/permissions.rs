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
    ///
    /// Phase 3 rules (clients, projects, dashboard):
    /// - Company Admin and Project Manager: everything (incl. archive/restore)
    /// - Engineer and Estimator: view, create, edit
    /// - Accountant and Viewer: view only
    pub fn can(self, permission: Permission) -> bool {
        use Permission::*;
        match permission {
            ViewApp
            | ChangeOwnPassword
            | ViewClients
            | ViewProjects
            | ViewDashboard => true,
            EditClients | EditProjects => matches!(
                self,
                Role::CompanyAdmin | Role::ProjectManager | Role::Engineer | Role::Estimator
            ),
            ArchiveClients | ArchiveProjects => {
                matches!(self, Role::CompanyAdmin | Role::ProjectManager)
            }
            ManageUsers | ManageOrganization => matches!(self, Role::CompanyAdmin),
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
    /// View clients.
    ViewClients,
    /// Create and edit clients.
    EditClients,
    /// Archive and restore clients.
    ArchiveClients,
    /// View projects.
    ViewProjects,
    /// Create and edit projects.
    EditProjects,
    /// Archive and restore projects.
    ArchiveProjects,
    /// View the dashboard summary.
    ViewDashboard,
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

    #[test]
    fn phase3_permission_matrix() {
        use Permission::*;
        // View permissions: every role.
        for role in ALL_ROLES {
            for p in [ViewClients, ViewProjects, ViewDashboard] {
                assert!(role.can(p), "{role:?} should have {p:?}");
            }
        }
        // Edit: admin, PM, engineer, estimator — not accountant/viewer.
        for role in ALL_ROLES {
            let can_edit = matches!(
                role,
                Role::CompanyAdmin | Role::ProjectManager | Role::Engineer | Role::Estimator
            );
            assert_eq!(role.can(EditClients), can_edit, "{role:?} edit clients");
            assert_eq!(role.can(EditProjects), can_edit, "{role:?} edit projects");
            let can_archive = matches!(role, Role::CompanyAdmin | Role::ProjectManager);
            assert_eq!(
                role.can(ArchiveClients),
                can_archive,
                "{role:?} archive clients"
            );
            assert_eq!(
                role.can(ArchiveProjects),
                can_archive,
                "{role:?} archive projects"
            );
        }
    }
}
