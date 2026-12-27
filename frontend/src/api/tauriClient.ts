import { invoke } from '@tauri-apps/api/core';

import { ApiError, type ApiClient } from './client';
import type { SystemStatus } from './types';

/** Tauri invoke implementation used by the desktop build. */
export function createTauriClient(): ApiClient {
  return {
    async getSystemStatus(): Promise<SystemStatus> {
      try {
        return await invoke<SystemStatus>('system_status');
      } catch (cause) {
        throw new ApiError(
          cause instanceof Error ? cause.message : String(cause),
        );
      }
    },
  };
}
