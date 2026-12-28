import type {
  AuthStateResponse,
  ChangePasswordRequest,
  Client,
  CreateClientRequest,
  CreateProjectRequest,
  CreateUserRequest,
  DashboardSummary,
  ListProjectsParams,
  LoginRequest,
  Organization,
  Project,
  ProjectListResponse,
  RecoveryResetRequest,
  RecoveryResetResult,
  SessionInfo,
  SetupOrganizationRequest,
  SetupResult,
  SystemStatus,
  UpdateClientRequest,
  UpdateOrganizationRequest,
  UpdateProjectRequest,
  UpdateUserRequest,
  User,
} from './types';
import type { HealthError } from './types';

/** Typed error thrown by every ApiClient implementation. */
export class ApiError extends Error {
  readonly status: number | null;
  readonly body: HealthError | null;

  constructor(message: string, status: number | null = null, body: HealthError | null = null) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.body = body;
  }
}

/**
 * The single typed API surface used by all UI code.
 * Two implementations exist (HTTP for web, Tauri invoke for desktop) and are
 * selected at build time in `index.ts`. Components must only use this
 * interface — never `fetch` or `invoke` directly.
 */
export interface ApiClient {
  getSystemStatus(): Promise<SystemStatus>;
  /** Current auth state: whether first-run setup is needed and the session. */
  getAuthState(): Promise<AuthStateResponse>;
  login(req: LoginRequest): Promise<SessionInfo>;
  logout(): Promise<void>;
  /** Everyone can change their own password. */
  changePassword(req: ChangePasswordRequest): Promise<void>;
  /** Desktop only: first-run organization + admin setup. */
  setupOrganization(req: SetupOrganizationRequest): Promise<SetupResult>;
  /** Desktop only: offline password reset with the recovery key. */
  resetPasswordWithRecoveryKey(req: RecoveryResetRequest): Promise<RecoveryResetResult>;
  listUsers(): Promise<User[]>;
  createUser(req: CreateUserRequest): Promise<User>;
  updateUser(id: string, req: UpdateUserRequest): Promise<User>;
  getOrganization(): Promise<Organization>;
  updateOrganization(req: UpdateOrganizationRequest): Promise<Organization>;
  // ----- Phase 3: clients -----
  listClients(search?: string, includeArchived?: boolean): Promise<Client[]>;
  getClient(id: string): Promise<Client>;
  createClient(req: CreateClientRequest): Promise<Client>;
  updateClient(id: string, req: UpdateClientRequest): Promise<Client>;
  archiveClient(id: string): Promise<Client>;
  restoreClient(id: string): Promise<Client>;
  // ----- Phase 3: projects & dashboard -----
  listProjects(params?: ListProjectsParams): Promise<ProjectListResponse>;
  getProject(id: string): Promise<Project>;
  createProject(req: CreateProjectRequest): Promise<Project>;
  updateProject(id: string, req: UpdateProjectRequest): Promise<Project>;
  archiveProject(id: string): Promise<Project>;
  restoreProject(id: string): Promise<Project>;
  getDashboard(): Promise<DashboardSummary>;
}
