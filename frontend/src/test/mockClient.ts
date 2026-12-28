import { vi } from 'vitest';

import type { ApiClient } from '../api/client';
import type {
  AuthStateResponse,
  Client,
  Organization,
  Project,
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
  currency_code: 'BDT',
};

export const TEST_CLIENT: Client = {
  id: 'client-1',
  organization_id: TEST_ORG.id,
  name: 'Test Client',
  company: null,
  phone: null,
  email: null,
  address: null,
  notes: null,
  is_archived: false,
  version: 1,
  created_at: 1_700_000_000,
  updated_at: 1_700_000_000,
};

export const TEST_PROJECT: Project = {
  id: 'project-1',
  organization_id: TEST_ORG.id,
  code: 'PRJ-001',
  name: 'Test Project',
  client_id: TEST_CLIENT.id,
  client_name: TEST_CLIENT.name,
  location: null,
  project_type: 'residential',
  building_type: null,
  floors: null,
  land_area: null,
  land_unit: null,
  construction_area: null,
  construction_unit: null,
  start_date: null,
  expected_end_date: null,
  status: 'planning',
  estimated_budget: null,
  notes: null,
  is_archived: false,
  version: 1,
  created_at: 1_700_000_000,
  updated_at: 1_700_000_000,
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
    listClients: vi.fn(async () => [TEST_CLIENT]),
    getClient: vi.fn(async () => TEST_CLIENT),
    createClient: vi.fn(async () => TEST_CLIENT),
    updateClient: vi.fn(async () => TEST_CLIENT),
    archiveClient: vi.fn(async () => TEST_CLIENT),
    restoreClient: vi.fn(async () => TEST_CLIENT),
    listProjects: vi.fn(async () => ({
      items: [TEST_PROJECT],
      total: 1,
      page: 1,
      page_size: 20,
    })),
    getProject: vi.fn(async () => TEST_PROJECT),
    createProject: vi.fn(async () => TEST_PROJECT),
    updateProject: vi.fn(async () => TEST_PROJECT),
    archiveProject: vi.fn(async () => TEST_PROJECT),
    restoreProject: vi.fn(async () => TEST_PROJECT),
    getDashboard: vi.fn(async () => ({
      total_projects: 1,
      active_projects: 1,
      completed_projects: 0,
      total_budget: 0,
      recent_projects: [TEST_PROJECT],
      currency_code: 'BDT',
    })),
    ...overrides,
  };
}
