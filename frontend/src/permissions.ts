import type { Role } from './api/types';

/**
 * UI-side mirror of `Role::can` in crates/core/src/permissions.rs.
 * This only controls visibility — the server and Tauri commands enforce the
 * same rules independently.
 */
export function canManageUsers(role: Role): boolean {
  return role === 'company_admin';
}

export function canManageOrganization(role: Role): boolean {
  return role === 'company_admin';
}

/** Mirror of `Permission::EditClients` / `EditProjects` in crates/core. */
export function canEditProjects(role: Role): boolean {
  return (
    role === 'company_admin' ||
    role === 'project_manager' ||
    role === 'engineer' ||
    role === 'estimator'
  );
}

/** Mirror of `Permission::ArchiveClients` / `ArchiveProjects`. */
export function canArchiveProjects(role: Role): boolean {
  return role === 'company_admin' || role === 'project_manager';
}

export function roleLabel(role: Role): string {
  switch (role) {
    case 'company_admin':
      return 'Company Admin';
    case 'engineer':
      return 'Engineer';
    case 'estimator':
      return 'Estimator';
    case 'accountant':
      return 'Accountant';
    case 'project_manager':
      return 'Project Manager';
    case 'viewer':
      return 'Viewer';
  }
}
