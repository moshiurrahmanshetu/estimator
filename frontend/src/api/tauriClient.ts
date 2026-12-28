import { invoke } from '@tauri-apps/api/core';

import { ApiError, type ApiClient } from './client';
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

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (cause) {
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
  };
}
