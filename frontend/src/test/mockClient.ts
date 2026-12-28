import { vi } from 'vitest';

import type { ApiClient } from '../api/client';
import type {
  AuthStateResponse,
  Organization,
  SessionInfo,
  SystemStatus,
  User,
} from '../api/types';
import type { Role } from '../api/types';

export const TEST_ORG: Organization = {
  id: 'org-1',
  name: 'Test Org',
  address: null,
  phone: null,
};

export function testUser(role: Role = 'company_admin', id = 'user-1'): User {
  return {
    id,
    organization_id: TEST_ORG.id,
    email: `${id}@example.com`,
    display_name: 'Test User',
    role,
    is_active: true,
    created_at: 1_700_000_000,
  };
}

export function testSession(role: Role = 'company_admin'): SessionInfo {
  return {
    user: testUser(role),
    organization: TEST_ORG,
    csrf_token: 'csrf-token',
  };
}

export const TEST_STATUS: SystemStatus = {
  app_version: '0.1.0',
  core_version: '0.1.0',
  platform: 'web',
  database_engine: 'mysql',
  connection_state: 'connected',
  schema_version: '2',
};

export const LOGGED_OUT: AuthStateResponse = {
  needs_setup: false,
  session: null,
};

/** A fully-implemented ApiClient mock; override individual methods per test. */
export function mockClient(overrides: Partial<ApiClient> = {}): ApiClient {
  return {
    getSystemStatus: vi.fn(async () => TEST_STATUS),
    getAuthState: vi.fn(async () => LOGGED_OUT),
    login: vi.fn(async () => testSession()),
    logout: vi.fn(async () => undefined),
    changePassword: vi.fn(async () => undefined),
    setupOrganization: vi.fn(),
    resetPasswordWithRecoveryKey: vi.fn(),
    listUsers: vi.fn(async () => [testUser()]),
    createUser: vi.fn(),
    updateUser: vi.fn(),
    getOrganization: vi.fn(async () => TEST_ORG),
    updateOrganization: vi.fn(async () => TEST_ORG),
    ...overrides,
  };
}
