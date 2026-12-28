import { useCallback, useEffect, useState } from 'react';

import { apiClient } from '../api';
import type { ApiClient } from '../api/client';
import type { DashboardSummary, Project } from '../api/types';
import { formatMoney, projectStatusLabel, projectTypeLabel, unixToDateInput } from '../format';

interface DashboardPageProps {
  client?: ApiClient;
  onSessionEnded?: () => void;
  onOpenProject?: (projectId: string) => void;
}

function StatCard({ label, value }: { label: string; value: string }) {
  return (
    <div className="stat-card">
      <div className="stat-label">{label}</div>
      <div className="stat-value">{value}</div>
    </div>
  );
}

export function DashboardPage({
  client = apiClient,
  onSessionEnded,
  onOpenProject,
}: DashboardPageProps) {
  const [summary, setSummary] = useState<DashboardSummary | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    client
      .getDashboard()
      .then((s) => {
        setSummary(s);
        setError(null);
      })
      .catch((cause: unknown) => {
        setError(cause instanceof Error ? cause.message : String(cause));
        onSessionEnded?.();
      })
      .finally(() => setLoading(false));
  }, [client, onSessionEnded]);

  useEffect(() => {
    load();
  }, [load]);

  return (
    <section className="page" aria-labelledby="dashboard-heading">
      <h1 id="dashboard-heading">Dashboard</h1>
      {loading && (
        <p className="status-message" role="status">
          Loading…
        </p>
      )}
      {error && (
        <div className="status-error" role="alert">
          <p>{error}</p>
          <button
            type="button"
            className="retry-button"
            onClick={() => {
              setLoading(true);
              load();
            }}
          >
            Retry
          </button>
        </div>
      )}
      {!loading && !error && summary && (
        <>
          <div className="stat-grid">
            <StatCard label="Total Projects" value={String(summary.total_projects)} />
            <StatCard label="Active Projects" value={String(summary.active_projects)} />
            <StatCard label="Completed" value={String(summary.completed_projects)} />
            <StatCard
              label="Total Budget"
              value={formatMoney(summary.total_budget, summary.currency_code)}
            />
          </div>

          <h2>Recently Updated</h2>
          {summary.recent_projects.length === 0 ? (
            <p className="status-message">No projects yet.</p>
          ) : (
            <table className="data-table">
              <thead>
                <tr>
                  <th>Code</th>
                  <th>Name</th>
                  <th>Client</th>
                  <th>Type</th>
                  <th>Status</th>
                  <th>Updated</th>
                </tr>
              </thead>
              <tbody>
                {summary.recent_projects.map((p: Project) => (
                  <tr key={p.id}>
                    <td>{p.code}</td>
                    <td>
                      {onOpenProject ? (
                        <button
                          type="button"
                          className="link-button"
                          onClick={() => onOpenProject(p.id)}
                        >
                          {p.name}
                        </button>
                      ) : (
                        p.name
                      )}
                    </td>
                    <td>{p.client_name ?? '—'}</td>
                    <td>{projectTypeLabel(p.project_type)}</td>
                    <td>{projectStatusLabel(p.status)}</td>
                    <td>{unixToDateInput(p.updated_at)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </>
      )}
    </section>
  );
}
