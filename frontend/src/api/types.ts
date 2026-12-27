/**
 * TypeScript mirror of `estimator_core::SystemStatus` and `HealthError`.
 *
 * KEEP IN SYNC with crates/core/src/lib.rs. Drift is caught by
 * src/api/types.test.ts, which asserts the exact serialized field names
 * produced by the Rust serde impl.
 */

export type Platform = 'web' | 'desktop';
export type DatabaseEngine = 'mysql' | 'sqlite';
export type ConnectionState = 'connected' | 'disconnected';

export interface SystemStatus {
  app_version: string;
  core_version: string;
  platform: Platform;
  database_engine: DatabaseEngine;
  connection_state: ConnectionState;
  schema_version: string | null;
}

export interface HealthError {
  error: string;
  message: string;
}
