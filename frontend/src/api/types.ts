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
  /** Per-field validation problems (only on `validation_error` responses). */
  fields?: FieldError[];
}

/** Mirrors `estimator_core::domain::FieldError`. */
export interface FieldError {
  field: string;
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
  /** ISO 4217 currency code used for budgets (e.g. "BDT"). */
  currency_code: string;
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
  /** ISO 4217 code; omit to keep the current value. */
  currency_code?: string | null;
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

// ---------- Phase 3: clients, projects, dashboard ----------

/** Mirrors `estimator_core::domain::Client`. */
export interface Client {
  id: string;
  organization_id: string;
  name: string;
  company: string | null;
  phone: string | null;
  email: string | null;
  address: string | null;
  notes: string | null;
  is_archived: boolean;
  /** Optimistic-lock version; send back on update. */
  version: number;
  created_at: number;
  updated_at: number;
}

/** Editable client fields (create and update share this shape). */
export interface ClientInput {
  name: string;
  company?: string | null;
  phone?: string | null;
  email?: string | null;
  address?: string | null;
  notes?: string | null;
}

export interface CreateClientRequest {
  name: string;
  company?: string | null;
  phone?: string | null;
  email?: string | null;
  address?: string | null;
  notes?: string | null;
}

export interface UpdateClientRequest extends CreateClientRequest {
  version: number;
}

export type ProjectType =
  | 'residential'
  | 'commercial'
  | 'apartment'
  | 'industrial'
  | 'road_highway'
  | 'bridge'
  | 'boundary_wall'
  | 'interior'
  | 'other';

export const PROJECT_TYPES: readonly ProjectType[] = [
  'residential',
  'commercial',
  'apartment',
  'industrial',
  'road_highway',
  'bridge',
  'boundary_wall',
  'interior',
  'other',
];

export type ProjectStatus =
  | 'planning'
  | 'estimating'
  | 'ongoing'
  | 'on_hold'
  | 'completed'
  | 'cancelled';

export const PROJECT_STATUSES: readonly ProjectStatus[] = [
  'planning',
  'estimating',
  'ongoing',
  'on_hold',
  'completed',
  'cancelled',
];

export type AreaUnit = 'sq_ft' | 'sq_m';

export const AREA_UNITS: readonly AreaUnit[] = ['sq_ft', 'sq_m'];

/**
 * Mirrors `estimator_core::domain::Project`. Money and area values are
 * scaled minor units (hundredths) — integers, never floats.
 */
export interface Project {
  id: string;
  organization_id: string;
  code: string;
  name: string;
  client_id: string | null;
  client_name: string | null;
  location: string | null;
  project_type: ProjectType;
  building_type: string | null;
  floors: number | null;
  land_area: number | null;
  land_unit: AreaUnit | null;
  construction_area: number | null;
  construction_unit: AreaUnit | null;
  /** ISO YYYY-MM-DD dates. */
  start_date: string | null;
  expected_end_date: string | null;
  status: ProjectStatus;
  /** Estimated budget in scaled minor units of the org currency. */
  estimated_budget: number | null;
  notes: string | null;
  is_archived: boolean;
  version: number;
  created_at: number;
  updated_at: number;
}

/**
 * Editable project fields. Decimal fields are strings ("1234.56") so no
 * precision is lost; the server validates and stores scaled minor units.
 */
export interface ProjectInput {
  code: string;
  name: string;
  client_id?: string | null;
  location?: string | null;
  project_type: ProjectType;
  building_type?: string | null;
  floors?: number | null;
  land_area?: string | null;
  land_unit?: AreaUnit | null;
  construction_area?: string | null;
  construction_unit?: AreaUnit | null;
  start_date?: string | null;
  expected_end_date?: string | null;
  status: ProjectStatus;
  estimated_budget?: string | null;
  notes?: string | null;
}

export type CreateProjectRequest = ProjectInput;

export interface UpdateProjectRequest extends ProjectInput {
  version: number;
}

/** Query parameters for the paginated project list. */
export interface ListProjectsParams {
  search?: string;
  status?: ProjectStatus;
  project_type?: ProjectType;
  include_archived?: boolean;
  sort?: string;
  order?: 'asc' | 'desc';
  page?: number;
  page_size?: number;
}

export interface ProjectListResponse {
  items: Project[];
  total: number;
  page: number;
  page_size: number;
}

/** Mirrors `estimator_core::domain::DashboardSummary`. */
export interface DashboardSummary {
  total_projects: number;
  active_projects: number;
  completed_projects: number;
  /** Sum of estimated budgets, scaled minor units of `currency_code`. */
  total_budget: number;
  recent_projects: Project[];
  currency_code: string;
}
