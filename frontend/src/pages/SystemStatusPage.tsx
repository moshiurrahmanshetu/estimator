import { useCallback, useEffect, useState } from 'react';


import { apiClient } from '../api';
import type { ApiClient } from '../api/client';
import { ApiError } from '../api/client';
import type { SystemStatus } from '../api/types';

type LoadState =
  | { kind: 'loading' }
  | { kind: 'success'; status: SystemStatus }
  | { kind: 'error'; message: string };

interface SystemStatusPageProps {
  client?: ApiClient;
}

export function SystemStatusPage({ client = apiClient }: SystemStatusPageProps) {
  const [state, setState] = useState<LoadState>({ kind: 'loading' });
  const [reloadKey, setReloadKey] = useState(0);

  useEffect(() => {
    let cancelled = false;
    client
      .getSystemStatus()
      .then((status) => {
        if (!cancelled) setState({ kind: 'success', status });
      })
      .catch((cause: unknown) => {
        if (cancelled) return;
        const message =
          cause instanceof ApiError || cause instanceof Error
            ? cause.message
            : String(cause);
        setState({ kind: 'error', message });
      });
    return () => {
      cancelled = true;
    };
  }, [client, reloadKey]);

  const retry = useCallback(() => {
    setState({ kind: 'loading' });
    setReloadKey((k) => k + 1);
  }, []);

  return (
    <section className="page" aria-labelledby="system-status-heading">
      <h1 id="system-status-heading">System Status</h1>
      {state.kind === 'loading' && (
        <p className="status-message" role="status">
          Loading system status…
        </p>
      )}
      {state.kind === 'error' && (
        <div className="status-error" role="alert">
          <p>Could not retrieve system status: {state.message}</p>
          <button type="button" className="retry-button" onClick={retry}>
            Retry
          </button>
        </div>
      )}
      {state.kind === 'success' && (
        <dl className="status-grid">
          <dt>App version</dt>
          <dd>{state.status.app_version}</dd>
          <dt>Core version</dt>
          <dd>{state.status.core_version}</dd>
          <dt>Platform</dt>
          <dd>{state.status.platform}</dd>
          <dt>Database engine</dt>
          <dd>{state.status.database_engine}</dd>
          <dt>Connection state</dt>
          <dd>{state.status.connection_state}</dd>
          <dt>Schema version</dt>
          <dd>{state.status.schema_version ?? 'unknown'}</dd>
        </dl>
      )}
    </section>
  );
}
