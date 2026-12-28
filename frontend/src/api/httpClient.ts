import { ApiError, type ApiClient } from './client';
import type {
  AuthStateResponse,
  ChangePasswordRequest,
  Client,
  CreateClientRequest,
  CreateProjectRequest,
  CreateUserRequest,
  DashboardSummary,
  HealthError,
  ListProjectsParams,
  LoginRequest,
  Organization,
  Project,
  ProjectListResponse,
  RecoveryResetResult,
  SessionInfo,
  SetupResult,
  SystemStatus,
  UpdateClientRequest,
  UpdateOrganizationRequest,
  UpdateProjectRequest,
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

    async listClients(search?: string, includeArchived?: boolean): Promise<Client[]> {
      const params = new URLSearchParams();
      if (search) params.set('search', search);
      if (includeArchived) params.set('include_archived', 'true');
      const qs = params.toString();
      return request<Client[]>('GET', `/api/clients${qs ? `?${qs}` : ''}`);
    },

    async getClient(id: string): Promise<Client> {
      return request<Client>('GET', `/api/clients/${encodeURIComponent(id)}`);
    },

    async createClient(req: CreateClientRequest): Promise<Client> {
      return request<Client>('POST', '/api/clients', req);
    },

    async updateClient(id: string, req: UpdateClientRequest): Promise<Client> {
      return request<Client>('PATCH', `/api/clients/${encodeURIComponent(id)}`, req);
    },

    async archiveClient(id: string): Promise<Client> {
      return request<Client>('POST', `/api/clients/${encodeURIComponent(id)}/archive`, {});
    },

    async restoreClient(id: string): Promise<Client> {
      return request<Client>('POST', `/api/clients/${encodeURIComponent(id)}/restore`, {});
    },

    async listProjects(params: ListProjectsParams = {}): Promise<ProjectListResponse> {
      const qs = new URLSearchParams();
      if (params.search) qs.set('search', params.search);
      if (params.status) qs.set('status', params.status);
      if (params.project_type) qs.set('project_type', params.project_type);
      if (params.include_archived) qs.set('include_archived', 'true');
      if (params.sort) qs.set('sort', params.sort);
      if (params.order) qs.set('order', params.order);
      if (params.page !== undefined) qs.set('page', String(params.page));
      if (params.page_size !== undefined) qs.set('page_size', String(params.page_size));
      const query = qs.toString();
      return request<ProjectListResponse>('GET', `/api/projects${query ? `?${query}` : ''}`);
    },

    async getProject(id: string): Promise<Project> {
      return request<Project>('GET', `/api/projects/${encodeURIComponent(id)}`);
    },

    async createProject(req: CreateProjectRequest): Promise<Project> {
      return request<Project>('POST', '/api/projects', req);
    },

    async updateProject(id: string, req: UpdateProjectRequest): Promise<Project> {
      return request<Project>('PATCH', `/api/projects/${encodeURIComponent(id)}`, req);
    },

    async archiveProject(id: string): Promise<Project> {
      return request<Project>('POST', `/api/projects/${encodeURIComponent(id)}/archive`, {});
    },

    async restoreProject(id: string): Promise<Project> {
      return request<Project>('POST', `/api/projects/${encodeURIComponent(id)}/restore`, {});
    },

    async getDashboard(): Promise<DashboardSummary> {
      return request<DashboardSummary>('GET', '/api/dashboard');
    },
  };
}
