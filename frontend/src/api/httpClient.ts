import { ApiError, type ApiClient } from './client';
import type { HealthError, SystemStatus } from './types';

/** HTTP implementation used by the web build. */
export function createHttpClient(baseUrl = ''): ApiClient {
  return {
    async getSystemStatus(): Promise<SystemStatus> {
      let response: Response;
      try {
        response = await fetch(`${baseUrl}/api/health`, {
          headers: { Accept: 'application/json' },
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
        const body = parsed as HealthError | null;
        throw new ApiError(
          body?.message ?? `request failed with HTTP ${response.status}`,
          response.status,
          body,
        );
      }

      return parsed as SystemStatus;
    },
  };
}
