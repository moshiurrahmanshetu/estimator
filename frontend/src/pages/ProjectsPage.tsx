import { useCallback, useEffect, useState } from 'react';

import { apiClient } from '../api';
import type { ApiClient } from '../api/client';
import {
  PROJECT_STATUSES,
  PROJECT_TYPES,
  type ListProjectsParams,
  type Project,
  type ProjectStatus,
  type ProjectType,
} from '../api/types';
import { formatMoney, projectStatusLabel, projectTypeLabel, unixToDateInput } from '../format';
import { useAuth } from '../auth';

const PAGE_SIZE = 20;

interface ProjectsPageProps {
  client?: ApiClient;
  onSessionEnded?: () => void;
  onOpenProject?: (projectId: string) => void;
  onNewProject?: () => void;
}

export function ProjectsPage({
  client = apiClient,
  onSessionEnded,
  onOpenProject,
  onNewProject,
}: ProjectsPageProps) {
  const { session } = useAuth();
  const currency = session?.organization.currency_code ?? 'BDT';

  const [items, setItems] = useState<Project[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [search, setSearch] = useState('');
  const [status, setStatus] = useState<ProjectStatus | ''>('');
  const [projectType, setProjectType] = useState<ProjectType | ''>('');
  const [includeArchived, setIncludeArchived] = useState(false);
  const [sort, setSort] = useState('updated_at');
  const [order, setOrder] = useState<'asc' | 'desc'>('desc');

  const load = useCallback(() => {
    const params: ListProjectsParams = {
      page,
      page_size: PAGE_SIZE,
      sort,
      order,
      include_archived: includeArchived || undefined,
      search: search || undefined,
      status: status || undefined,
      project_type: projectType || undefined,
    };
    client
      .listProjects(params)
      .then((res) => {
        setItems(res.items);
        setTotal(res.total);
        setError(null);
      })
      .catch((cause: unknown) => {
        setError(cause instanceof Error ? cause.message : String(cause));
        onSessionEnded?.();
      })
      .finally(() => setLoading(false));
  }, [client, page, sort, order, includeArchived, search, status, projectType, onSessionEnded]);

  useEffect(() => {
    const t = setTimeout(load, search ? 250 : 0);
    return () => clearTimeout(t);
  }, [load, search]);

  const totalPages = Math.max(1, Math.ceil(total / PAGE_SIZE));

  return (
    <section className="page" aria-labelledby="projects-heading">
      <div className="page-header">
        <h1 id="projects-heading">Projects</h1>
        {onNewProject && (
          <button type="button" className="primary-button" onClick={onNewProject}>
            New project
          </button>
        )}
      </div>
      <div className="filter-bar">
        <input
          type="search"
          placeholder="Search code, name, location…"
          value={search}
          onChange={(e) => {
            setSearch(e.target.value);
            setPage(1);
          }}
          aria-label="Search projects"
        />
        <select
          value={status}
          onChange={(e) => {
            setStatus(e.target.value as ProjectStatus | '');
            setPage(1);
          }}
          aria-label="Filter by status"
        >
          <option value="">All statuses</option>
          {PROJECT_STATUSES.map((s) => (
            <option key={s} value={s}>
              {projectStatusLabel(s)}
            </option>
          ))}
        </select>
        <select
          value={projectType}
          onChange={(e) => {
            setProjectType(e.target.value as ProjectType | '');
            setPage(1);
          }}
          aria-label="Filter by project type"
        >
          <option value="">All types</option>
          {PROJECT_TYPES.map((t) => (
            <option key={t} value={t}>
              {projectTypeLabel(t)}
            </option>
          ))}
        </select>
        <select
          value={sort}
          onChange={(e) => {
            setSort(e.target.value);
            setPage(1);
          }}
          aria-label="Sort by"
        >
          <option value="updated_at">Last updated</option>
          <option value="created_at">Created</option>
          <option value="name">Name</option>
          <option value="code">Code</option>
          <option value="status">Status</option>
          <option value="project_type">Type</option>
          <option value="start_date">Start date</option>
          <option value="estimated_budget">Budget</option>
        </select>
        <select
          value={order}
          onChange={(e) => {
            setOrder(e.target.value as 'asc' | 'desc');
            setPage(1);
          }}
          aria-label="Sort direction"
        >
          <option value="desc">Descending</option>
          <option value="asc">Ascending</option>
        </select>
        <label className="checkbox-label">
          <input
            type="checkbox"
            checked={includeArchived}
            onChange={(e) => {
              setIncludeArchived(e.target.checked);
              setPage(1);
            }}
          />
          Show archived
        </label>
      </div>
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
      {!loading && !error && (
        <>
          <table className="data-table">
            <thead>
              <tr>
                <th>Code</th>
                <th>Name</th>
                <th>Client</th>
                <th>Type</th>
                <th>Status</th>
                <th>Budget</th>
                <th>Updated</th>
              </tr>
            </thead>
            <tbody>
              {items.length === 0 && (
                <tr>
                  <td colSpan={7} className="status-message">
                    No projects found.
                  </td>
                </tr>
              )}
              {items.map((p) => (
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
                    {p.is_archived && ' (archived)'}
                  </td>
                  <td>{p.client_name ?? '—'}</td>
                  <td>{projectTypeLabel(p.project_type)}</td>
                  <td>{projectStatusLabel(p.status)}</td>
                  <td>{formatMoney(p.estimated_budget, currency)}</td>
                  <td>{unixToDateInput(p.updated_at)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className="pagination">
            <span className="status-message">
              {total} project{total === 1 ? '' : 's'} — page {page} of {totalPages}
            </span>
            <div className="form-actions">
              <button
                type="button"
                className="link-button"
                disabled={page <= 1 || loading}
                onClick={() => setPage((p) => Math.max(1, p - 1))}
              >
                ← Previous
              </button>
              <button
                type="button"
                className="link-button"
                disabled={page >= totalPages || loading}
                onClick={() => setPage((p) => p + 1)}
              >
                Next →
              </button>
            </div>
          </div>
        </>
      )}
    </section>
  );
}
