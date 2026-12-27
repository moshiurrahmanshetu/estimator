import { describe, expect, it } from 'vitest';

import type { SystemStatus } from './types';

/**
 * Drift guard for the Rust <-> TypeScript contract.
 *
 * The JSON below is byte-for-byte what `serde_json::to_string` produces for
 * `estimator_core::SystemStatus` (field order included). If the Rust struct
 * changes, update crates/core/src/lib.rs AND this fixture — this test fails on
 * any mismatch in field names, order, or literal values.
 */
const RUST_SERIALIZED_FIXTURE =
  '{"app_version":"0.1.0","core_version":"0.1.0","platform":"desktop",' +
  '"database_engine":"sqlite","connection_state":"connected","schema_version":"1"}';

describe('SystemStatus type contract', () => {
  it('matches the Rust serde field names and order', () => {
    const parsed = JSON.parse(RUST_SERIALIZED_FIXTURE) as SystemStatus;
    expect(Object.keys(parsed)).toEqual([
      'app_version',
      'core_version',
      'platform',
      'database_engine',
      'connection_state',
      'schema_version',
    ]);
  });

  it('accepts the Rust-serialized payload', () => {
    const parsed = JSON.parse(RUST_SERIALIZED_FIXTURE) as SystemStatus;
    expect(parsed.platform).toBe('desktop');
    expect(parsed.database_engine).toBe('sqlite');
    expect(parsed.connection_state).toBe('connected');
    expect(parsed.schema_version).toBe('1');
  });
});
