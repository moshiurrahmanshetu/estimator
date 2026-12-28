import { afterEach, describe, expect, it, vi } from 'vitest';

import { createHttpClient } from './httpClient';
import { ApiError } from './client';
import { testSession, TEST_ORG, testUser } from '../test/mockClient';
import type { SessionInfo } from './types';

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('httpClient', () => {
  it('sends credentials and no CSRF header on GET requests', async () => {
    const fetchMock = vi.fn(async () => jsonResponse(200, testSession()));
    vi.stubGlobal('fetch', fetchMock);
    const client = createHttpClient();

    await client.getAuthState();

    const call = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    const [url, init] = call;
    expect(url).toBe('/api/auth/session');
    expect(init.method).toBe('GET');
    expect(init.credentials).toBe('same-origin');
    const headers = init.headers as Record<string, string>;
    expect(headers['X-CSRF-Token']).toBeUndefined();
  });

  it('stores the CSRF token from login and sends it on mutations', async () => {
    const session: SessionInfo = {
      ...testSession(),
      csrf_token: 'tok-123',
    };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(jsonResponse(200, session)) // login
      .mockResolvedValueOnce(jsonResponse(200, {})); // logout
    vi.stubGlobal('fetch', fetchMock);
    const client = createHttpClient();

    await client.login({ email: 'a@b.com', password: 'x'.repeat(12) });
    await client.logout();

    const loginInit = fetchMock.mock.calls[0][1] as RequestInit;
    expect((loginInit.headers as Record<string, string>)['X-CSRF-Token']).toBeUndefined();
    const logoutInit = fetchMock.mock.calls[1][1] as RequestInit;
    expect((logoutInit.headers as Record<string, string>)['X-CSRF-Token']).toBe('tok-123');
  });

  it('returns a null session on 401 from /api/auth/session', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () =>
        jsonResponse(401, { error: 'unauthorized', message: 'authentication required' }),
      ),
    );
    const client = createHttpClient();
    const state = await client.getAuthState();
    expect(state).toEqual({ needs_setup: false, session: null });
  });

  it('surfaces server error messages as ApiError', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () =>
        jsonResponse(403, { error: 'forbidden', message: 'insufficient permissions' }),
      ),
    );
    const client = createHttpClient();
    await expect(client.listUsers()).rejects.toMatchObject({
      name: 'ApiError',
      status: 403,
      message: 'insufficient permissions',
    });
    await expect(client.listUsers()).rejects.toBeInstanceOf(ApiError);
  });

  it('wraps network failures in ApiError', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        throw new TypeError('fetch failed');
      }),
    );
    const client = createHttpClient();
    await expect(client.getSystemStatus()).rejects.toBeInstanceOf(ApiError);
  });

  it('PATCHes a user through the typed client', async () => {
    const updated = { ...testUser('viewer'), role: 'engineer' as const };
    const fetchMock = vi.fn(async () => jsonResponse(200, updated));
    vi.stubGlobal('fetch', fetchMock);
    const client = createHttpClient();

    const result = await client.updateUser('user-9', { role: 'engineer' });

    expect(result.role).toBe('engineer');
    const call = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    const [url, init] = call;
    expect(url).toBe('/api/users/user-9');
    expect(init.method).toBe('PATCH');
    expect(JSON.parse(init.body as string)).toEqual({ role: 'engineer' });
    expect(TEST_ORG.id).toBe('org-1');
  });
});
