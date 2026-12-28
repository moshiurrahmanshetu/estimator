import { invoke } from '@tauri-apps/api/core';

import { ApiError, type ApiClient } from './client';
import type {
  AuthStateResponse,
  ChangePasswordRequest,
  Client,
  CreateClientRequest,
  CreateProjectRequest,
  CreateUserRequest,
  DashboardSummary,
  FieldError,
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

/** Shape of the serialized `CommandError` returned by Tauri commands. */
interface CommandErrorBody {
  message?: unknown;
  fields?: unknown;
}

function isCommandErrorBody(value: unknown): value is CommandErrorBody {
  return typeof value === 'object' && value !== null && 'message' in value;
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (cause) {
    // Tauri rejects with the serialized CommandError: { message, fields? }.
    if (isCommandErrorBody(cause)) {
      const body = cause as CommandErrorBody;
      const message = typeof body.message === 'string' ? body.message : String(cause);
      const fields = Array.isArray(body.fields) ? (body.fields as FieldError[]) : undefined;
      throw new ApiError(message, null, {
        error: 'command_error',
        message,
        fields,
      });
    }
    throw new ApiError(cause instanceof Error ? cause.message : String(cause));
  }
}

/** Tauri invoke implementation used by the desktop build. */
export function createTauriClient(): ApiClient {
  return {
    getSystemStatus: () => call<SystemStatus>('system_status'),
    getAuthState: () => call<AuthStateResponse>('auth_state'),
    login: (req: LoginRequest) => call<SessionInfo>('login', { req }),
    logout: () => call<void>('logout'),
    changePassword: (req: ChangePasswordRequest) =>
      call<void>('change_own_password', { req }),
    setupOrganization: (req: SetupOrganizationRequest) =>
      call<SetupResult>('setup_organization', { req }),
    resetPasswordWithRecoveryKey: (req: RecoveryResetRequest) =>
      call<RecoveryResetResult>('reset_password_with_recovery_key', { req }),
    listUsers: () => call<User[]>('list_users'),
    createUser: (req: CreateUserRequest) => call<User>('create_user', { req }),
    updateUser: (id: string, req: UpdateUserRequest) =>
      call<User>('update_user', { userId: id, req }),
    getOrganization: () => call<Organization>('get_organization'),
    updateOrganization: (req: UpdateOrganizationRequest) =>
      call<Organization>('update_organization', { req }),

    listClients: (search?: string, includeArchived?: boolean) =>
      call<Client[]>('list_clients', {
        search: search ?? null,
        includeArchived: includeArchived ?? null,
      }),
    getClient: (id: string) => call<Client>('get_client', { clientId: id }),
    createClient: (req: CreateClientRequest) => call<Client>('create_client', { req }),
    updateClient: (id: string, req: UpdateClientRequest) =>
      call<Client>('update_client', { clientId: id, req }),
    archiveClient: (id: string) => call<Client>('archive_client', { clientId: id }),
    restoreClient: (id: string) => call<Client>('restore_client', { clientId: id }),

    listProjects: (params: ListProjectsParams = {}) =>
      call<ProjectListResponse>('list_projects', { req: params }),
    getProject: (id: string) => call<Project>('get_project', { projectId: id }),
    createProject: (req: CreateProjectRequest) => call<Project>('create_project', { req }),
    updateProject: (id: string, req: UpdateProjectRequest) =>
      call<Project>('update_project', { projectId: id, req }),
    archiveProject: (id: string) => call<Project>('archive_project', { projectId: id }),
    restoreProject: (id: string) => call<Project>('restore_project', { projectId: id }),
    getDashboard: () => call<DashboardSummary>('dashboard'),
  };
}
