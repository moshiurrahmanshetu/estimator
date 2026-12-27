import type { ApiClient } from './client';
import { createHttpClient } from './httpClient';
import { createTauriClient } from './tauriClient';

/**
 * Build-time transport selection. `__API_MODE__` is defined by vite.config.ts:
 * 'http' for `vite build`, 'tauri' for `vite build --mode desktop`.
 */
export const apiClient: ApiClient =
  __API_MODE__ === 'tauri' ? createTauriClient() : createHttpClient();
