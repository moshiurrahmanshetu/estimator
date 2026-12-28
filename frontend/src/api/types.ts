/**
 * TypeScript mirror of the shared DTOs in `crates/core/src/types.rs` and
 * `crates/core/src/permissions.rs`.
 *
 * KEEP IN SYNC with the Rust serde derives. Drift is caught by
 * src/api/types.test.ts — update both sides together.
 */

export type Platform = 'web' | 'desktop';
export type DatabaseEngine = 'mysql' | 'sqlite';
export type ConnectionState = 'connected' | 'disconnected';

export interface SystemStatus {
  app_version: string;
  core_version: string;
  platform: Platform;
  database_engine: DatabaseEngine;
  connection_state: ConnectionState;
  schema_version: string | null;
}

export interface HealthError {
  error: string;
  message: string;
}

/** Mirrors `estimator_core::Role` (serde snake_case). */
export type Role =
  | 'company_admin'
  | 'engineer'
  | 'estimator'
  | 'accountant'
  | 'project_manager'
  | 'viewer';

export const ROLES: readonly Role[] = [
  'company_admin',
  'engineer',
  'estimator',
  'accountant',
  'project_manager',
  'viewer',
];

export interface Organization {
  id: string;
  name: string;
  address: string | null;
  phone: string | null;
}

export interface User {
  id: string;
  organization_id: string;
  email: string;
  display_name: string;
  role: Role;
  is_active: boolean;
  /** Unix epoch seconds. */
  created_at: number;
}

export interface SessionInfo {
  user: User;
  organization: Organization;
  /** CSRF synchronizer token; echo in `X-CSRF-Token` on mutations (web). */
  csrf_token: string;
}

export interface AuthStateResponse {
  needs_setup: boolean;
  session: SessionInfo | null;
}

export interface LoginRequest {
  email: string;
  password: string;
}

export interface ChangePasswordRequest {
  current_password: string;
  new_password: string;
}

export interface CreateUserRequest {
  email: string;
  display_name: string;
  role: Role;
  password: string;
}

export interface UpdateUserRequest {
  role?: Role | null;
  is_active?: boolean | null;
  new_password?: string | null;
}

export interface UpdateOrganizationRequest {
  name: string;
  address: string | null;
  phone: string | null;
}

export interface SetupOrganizationRequest {
  organization_name: string;
  address: string | null;
  phone: string | null;
  admin_name: string;
  admin_email: string;
  admin_password: string;
}

export interface SetupResult {
  session: SessionInfo;
  /** Shown exactly once — only its hash is stored server-side. */
  recovery_key: string;
}

export interface RecoveryResetRequest {
  email: string;
  recovery_key: string;
  new_password: string;
}

export interface RecoveryResetResult {
  recovery_key: string;
}
