import type {
  AuthStateResponse,
  ChangePasswordRequest,
  CreateUserRequest,
  LoginRequest,
  Organization,
  RecoveryResetRequest,
  RecoveryResetResult,
  SessionInfo,
  SetupOrganizationRequest,
  SetupResult,
  SystemStatus,
  UpdateOrganizationRequest,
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
}
