import type { HealthError, SystemStatus } from './types';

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
 * selected at build time in `client.ts`. Components must only use this
 * interface — never `fetch` or `invoke` directly.
 */
export interface ApiClient {
  getSystemStatus(): Promise<SystemStatus>;
}
