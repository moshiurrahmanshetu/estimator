import { ApiError, type ApiClient } from './client';
import type {
  AuthStateResponse,
  ChangePasswordRequest,
  CreateUserRequest,
  HealthError,
  LoginRequest,
  Organization,
  RecoveryResetResult,
  SessionInfo,
  SetupResult,
  SystemStatus,
  UpdateOrganizationRequest,
  UpdateUserRequest,
  User,
} from './types';

const CSRF_HEADER = 'X-CSRF-Token';

/** HTTP implementation used by the web build. */
export function createHttpClient(baseUrl = ''): ApiClient {
  // CSRF synchronizer token from the current session; sent on mutations.
  let csrfToken: string | null = null;

  async function request<T>(
    method: string,
    path: string,
    body?: unknown,
  ): Promise<T> {
    const headers: Record<string, string> = {
      Accept: 'application/json',
    };
    if (body !== undefined) headers['Content-Type'] = 'application/json';
    if (method !== 'GET' && csrfToken !== null) {
      headers[CSRF_HEADER] = csrfToken;
    }

    let response: Response;
    try {
      response = await fetch(`${baseUrl}${path}`, {
        method,
        headers,
        credentials: 'same-origin',
        body: body === undefined ? undefined : JSON.stringify(body),
      });
    } catch (cause) {
      throw new ApiError(
        `network error: ${cause instanceof Error ? cause.message : String(cause)}`,
      );
    }

    const text = await response.text();
    let parsed: unknown = null;
    if (text.length > 0) {
      try {
        parsed = JSON.parse(text);
      } catch {
        throw new ApiError(`invalid JSON response (HTTP ${response.status})`, response.status);
      }
    }

    if (!response.ok) {
      const errBody = parsed as HealthError | null;
      throw new ApiError(
        errBody?.message ?? `request failed with HTTP ${response.status}`,
        response.status,
        errBody,
      );
    }

    return parsed as T;
  }

  function rememberSession(session: SessionInfo | null): void {
    csrfToken = session?.csrf_token ?? null;
  }

  return {
    async getSystemStatus(): Promise<SystemStatus> {
      return request<SystemStatus>('GET', '/api/health');
    },

    async getAuthState(): Promise<AuthStateResponse> {
      try {
        const session = await request<SessionInfo>('GET', '/api/auth/session');
        rememberSession(session);
        return { needs_setup: false, session };
      } catch (cause) {
        if (cause instanceof ApiError && cause.status === 401) {
          rememberSession(null);
          return { needs_setup: false, session: null };
        }
        throw cause;
      }
    },

    async login(req: LoginRequest): Promise<SessionInfo> {
      const session = await request<SessionInfo>('POST', '/api/auth/login', req);
      rememberSession(session);
      return session;
    },

    async logout(): Promise<void> {
      try {
        await request<void>('POST', '/api/auth/logout');
      } finally {
        rememberSession(null);
      }
    },

    async changePassword(req: ChangePasswordRequest): Promise<void> {
      await request<void>('POST', '/api/auth/change-password', req);
    },

    async setupOrganization(): Promise<SetupResult> {
      // Web organizations are created via the server CLI, not the UI.
      throw new ApiError('setup is only available in the desktop app', null);
    },

    async resetPasswordWithRecoveryKey(): Promise<RecoveryResetResult> {
      throw new ApiError('recovery key reset is only available in the desktop app', null);
    },

    async listUsers(): Promise<User[]> {
      return request<User[]>('GET', '/api/users');
    },

    async createUser(req: CreateUserRequest): Promise<User> {
      return request<User>('POST', '/api/users', req);
    },

    async updateUser(id: string, req: UpdateUserRequest): Promise<User> {
      return request<User>('PATCH', `/api/users/${encodeURIComponent(id)}`, req);
    },

    async getOrganization(): Promise<Organization> {
      return request<Organization>('GET', '/api/org');
    },

    async updateOrganization(req: UpdateOrganizationRequest): Promise<Organization> {
      return request<Organization>('PATCH', '/api/org', req);
    },
  };
}
