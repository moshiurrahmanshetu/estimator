import { useCallback, useEffect, useState, type FormEvent } from 'react';

import { apiClient } from '../api';
import { ApiError, type ApiClient } from '../api/client';
import {
  AREA_UNITS,
  PROJECT_STATUSES,
  PROJECT_TYPES,
  type AreaUnit,
  type Client,
  type Project,
  type ProjectInput,
  type ProjectStatus,
  type ProjectType,
} from '../api/types';
import { canArchiveProjects, canEditProjects } from '../permissions';
import { useAuth } from '../auth';
import {
  areaUnitLabel,
  formatArea,
  formatMoney,
  minorToInput,
  projectStatusLabel,
  projectTypeLabel,
  unixToDateInput,
} from '../format';

interface ProjectDetailPageProps {
  client?: ApiClient;
  /** `null` creates a new project. */
  projectId: string | null;
  onBack: () => void;
  onSaved?: (project: Project) => void;
  onSessionEnded?: () => void;
}

interface FormState {
  code: string;
  name: string;
  client_id: string;
  location: string;
  project_type: ProjectType;
  building_type: string;
  floors: string;
  land_area: string;
  land_unit: AreaUnit | '';
  construction_area: string;
  construction_unit: AreaUnit | '';
  start_date: string;
  expected_end_date: string;
  status: ProjectStatus;
  estimated_budget: string;
  notes: string;
}

function emptyForm(): FormState {
  return {
    code: '',
    name: '',
    client_id: '',
    location: '',
    project_type: 'other',
    building_type: '',
    floors: '',
    land_area: '',
    land_unit: '',
    construction_area: '',
    construction_unit: '',
    start_date: '',
    expected_end_date: '',
    status: 'planning',
    estimated_budget: '',
    notes: '',
  };
}

function formFromProject(p: Project): FormState {
  return {
    code: p.code,
    name: p.name,
    client_id: p.client_id ?? '',
    location: p.location ?? '',
    project_type: p.project_type,
    building_type: p.building_type ?? '',
    floors: p.floors === null ? '' : String(p.floors),
    land_area: minorToInput(p.land_area),
    land_unit: p.land_unit ?? '',
    construction_area: minorToInput(p.construction_area),
    construction_unit: p.construction_unit ?? '',
    start_date: p.start_date ?? '',
    expected_end_date: p.expected_end_date ?? '',
    status: p.status,
    estimated_budget: minorToInput(p.estimated_budget),
    notes: p.notes ?? '',
  };
}

function toInput(f: FormState): ProjectInput {
  return {
    code: f.code,
    name: f.name,
    client_id: f.client_id || null,
    location: f.location || null,
    project_type: f.project_type,
    building_type: f.building_type || null,
    floors: f.floors === '' ? null : Number.parseInt(f.floors, 10),
    land_area: f.land_area || null,
    land_unit: f.land_unit === '' ? null : f.land_unit,
    construction_area: f.construction_area || null,
    construction_unit: f.construction_unit === '' ? null : f.construction_unit,
    start_date: f.start_date || null,
    expected_end_date: f.expected_end_date || null,
    status: f.status,
    estimated_budget: f.estimated_budget || null,
    notes: f.notes || null,
  };
}

export function ProjectDetailPage({
  client = apiClient,
  projectId,
  onBack,
  onSaved,
  onSessionEnded,
}: ProjectDetailPageProps) {
  const { session } = useAuth();
  const role = session?.user.role;
  const canEdit = role ? canEditProjects(role) : false;
  const canArchive = role ? canArchiveProjects(role) : false;
  const currency = session?.organization.currency_code ?? 'BDT';
  const isNew = projectId === null;

  const [project, setProject] = useState<Project | null>(null);
  const [clients, setClients] = useState<Client[]>([]);
  const [form, setForm] = useState<FormState>(emptyForm);
  const [loading, setLoading] = useState(!isNew);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [fieldErrors, setFieldErrors] = useState<Record<string, string>>({});
  const [formError, setFormError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [conflict, setConflict] = useState(false);

  const load = useCallback(() => {
    if (isNew) return;
    client
      .getProject(projectId)
      .then((p) => {
        setProject(p);
        setForm(formFromProject(p));
        setError(null);
      })
      .catch((cause: unknown) => {
        setError(cause instanceof Error ? cause.message : String(cause));
        onSessionEnded?.();
      })
      .finally(() => setLoading(false));
  }, [client, projectId, isNew, onSessionEnded]);

  useEffect(() => {
    load();
  }, [load]);

  useEffect(() => {
    client
      .listClients(undefined, false)
      .then(setClients)
      .catch(() => setClients([]));
  }, [client]);

  function set<K extends keyof FormState>(key: K, value: FormState[K]) {
    setForm((f) => ({ ...f, [key]: value }));
  }

  const ferr = (name: string) =>
    fieldErrors[name] ? <span className="field-error">{fieldErrors[name]}</span> : null;

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setFormError(null);
    setFieldErrors({});
    setConflict(false);
    const input = toInput(form);
    try {
      const saved = isNew
        ? await client.createProject(input)
        : await client.updateProject(projectId as string, {
            ...input,
            version: project?.version ?? 0,
          });
      setProject(saved);
      setForm(formFromProject(saved));
      setNotice(isNew ? 'Project created.' : 'Project saved.');
      onSaved?.(saved);
    } catch (cause) {
      if (cause instanceof ApiError) {
        if (cause.body?.fields) {
          const map: Record<string, string> = {};
          for (const f of cause.body.fields) map[f.field] = f.message;
          setFieldErrors(map);
        }
        if (cause.status === 409) setConflict(true);
      }
      setFormError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function archiveToggle() {
    if (!project) return;
    setBusy(true);
    setFormError(null);
    try {
      const updated = project.is_archived
        ? await client.restoreProject(project.id)
        : await client.archiveProject(project.id);
      setProject(updated);
      setForm(formFromProject(updated));
      setNotice(updated.is_archived ? 'Project archived.' : 'Project restored.');
    } catch (cause) {
      setFormError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  if (loading) {
    return (
      <section className="page">
        <p className="status-message" role="status">
          Loading…
        </p>
      </section>
    );
  }
  if (error) {
    return (
      <section className="page">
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
      </section>
    );
  }

  const archived = project?.is_archived ?? false;

  return (
    <section className="page" aria-labelledby="project-heading">
      <div className="page-header">
        <h1 id="project-heading">
          {isNew ? 'New Project' : project ? `${project.code} — ${project.name}` : 'Project'}
        </h1>
        <button type="button" className="link-button" onClick={onBack}>
          ← Back to projects
        </button>
      </div>
      {notice && (
        <p className="form-notice" role="status">
          {notice}
        </p>
      )}
      {conflict && (
        <div className="status-error" role="alert">
          <p>
            This project was changed by someone else.{' '}
            <button
              type="button"
              className="link-button"
              onClick={() => {
                setLoading(true);
                load();
              }}
            >
              Reload latest version
            </button>
          </p>
        </div>
      )}
      {!canEdit ? (
        project && <ProjectReadOnly project={project} currency={currency} />
      ) : (
        <form className="auth-card entity-form" onSubmit={onSubmit}>
          {formError && (
            <p className="form-error" role="alert">
              {formError}
            </p>
          )}
          <div className="form-grid">
            <label>
              Project code *
              <input
                required
                value={form.code}
                onChange={(e) => set('code', e.target.value)}
                maxLength={50}
              />
              {ferr('code')}
            </label>
            <label>
              Name *
              <input
                required
                value={form.name}
                onChange={(e) => set('name', e.target.value)}
                maxLength={200}
              />
              {ferr('name')}
            </label>
            <label>
              Client
              <select
                value={form.client_id}
                onChange={(e) => set('client_id', e.target.value)}
              >
                <option value="">— None —</option>
                {clients.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                    {c.company ? ` (${c.company})` : ''}
                  </option>
                ))}
              </select>
              {ferr('client_id')}
            </label>
            <label>
              Location
              <input
                value={form.location}
                onChange={(e) => set('location', e.target.value)}
                maxLength={500}
              />
              {ferr('location')}
            </label>
            <label>
              Project type
              <select
                value={form.project_type}
                onChange={(e) => set('project_type', e.target.value as ProjectType)}
              >
                {PROJECT_TYPES.map((t) => (
                  <option key={t} value={t}>
                    {projectTypeLabel(t)}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Building type
              <input
                value={form.building_type}
                onChange={(e) => set('building_type', e.target.value)}
                maxLength={200}
              />
              {ferr('building_type')}
            </label>
            <label>
              Floors
              <input
                type="number"
                min={0}
                max={200}
                value={form.floors}
                onChange={(e) => set('floors', e.target.value)}
              />
              {ferr('floors')}
            </label>
            <label>
              Status
              <select
                value={form.status}
                onChange={(e) => set('status', e.target.value as ProjectStatus)}
              >
                {PROJECT_STATUSES.map((s) => (
                  <option key={s} value={s}>
                    {projectStatusLabel(s)}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Start date
              <input
                type="date"
                value={form.start_date}
                onChange={(e) => set('start_date', e.target.value)}
              />
              {ferr('start_date')}
            </label>
            <label>
              Expected end date
              <input
                type="date"
                value={form.expected_end_date}
                onChange={(e) => set('expected_end_date', e.target.value)}
              />
              {ferr('expected_end_date')}
            </label>
            <fieldset className="area-group">
              <legend>Land area</legend>
              <input
                inputMode="decimal"
                placeholder="e.g. 1200.50"
                value={form.land_area}
                onChange={(e) => set('land_area', e.target.value)}
                aria-label="Land area"
              />
              <select
                value={form.land_unit}
                onChange={(e) => set('land_unit', e.target.value as AreaUnit | '')}
                aria-label="Land area unit"
              >
                <option value="">unit…</option>
                {AREA_UNITS.map((u) => (
                  <option key={u} value={u}>
                    {areaUnitLabel(u)}
                  </option>
                ))}
              </select>
              {ferr('land_area')}
              {ferr('land_unit')}
            </fieldset>
            <fieldset className="area-group">
              <legend>Construction area</legend>
              <input
                inputMode="decimal"
                placeholder="e.g. 5000"
                value={form.construction_area}
                onChange={(e) => set('construction_area', e.target.value)}
                aria-label="Construction area"
              />
              <select
                value={form.construction_unit}
                onChange={(e) => set('construction_unit', e.target.value as AreaUnit | '')}
                aria-label="Construction area unit"
              >
                <option value="">unit…</option>
                {AREA_UNITS.map((u) => (
                  <option key={u} value={u}>
                    {areaUnitLabel(u)}
                  </option>
                ))}
              </select>
              {ferr('construction_area')}
              {ferr('construction_unit')}
            </fieldset>
            <label>
              Estimated budget ({currency})
              <input
                inputMode="decimal"
                placeholder="e.g. 1500000.00"
                value={form.estimated_budget}
                onChange={(e) => set('estimated_budget', e.target.value)}
              />
              {ferr('estimated_budget')}
            </label>
            <label className="span-2">
              Notes
              <textarea value={form.notes} onChange={(e) => set('notes', e.target.value)} rows={3} />
              {ferr('notes')}
            </label>
          </div>
          <div className="form-actions">
            <button type="submit" className="primary-button" disabled={busy}>
              {busy ? 'Saving…' : isNew ? 'Create project' : 'Save changes'}
            </button>
            {project && canArchive && (
              <button
                type="button"
                className="link-button"
                onClick={() => void archiveToggle()}
                disabled={busy}
              >
                {archived ? 'Restore' : 'Archive'}
              </button>
            )}
            {archived && <span className="status-message">This project is archived.</span>}
          </div>
        </form>
      )}
    </section>
  );
}

function ProjectReadOnly({ project, currency }: { project: Project; currency: string }) {
  const rows: [string, string][] = [
    ['Code', project.code],
    ['Name', project.name],
    ['Client', project.client_name ?? '—'],
    ['Location', project.location ?? '—'],
    ['Type', projectTypeLabel(project.project_type)],
    ['Building type', project.building_type ?? '—'],
    ['Floors', project.floors === null ? '—' : String(project.floors)],
    ['Land area', formatArea(project.land_area, project.land_unit)],
    ['Construction area', formatArea(project.construction_area, project.construction_unit)],
    ['Start date', project.start_date ?? '—'],
    ['Expected end', project.expected_end_date ?? '—'],
    ['Status', projectStatusLabel(project.status)],
    ['Estimated budget', formatMoney(project.estimated_budget, currency)],
    ['Notes', project.notes ?? '—'],
    ['Status flag', project.is_archived ? 'Archived' : 'Active'],
    ['Created', unixToDateInput(project.created_at)],
    ['Updated', unixToDateInput(project.updated_at)],
  ];
  return (
    <div className="auth-card entity-detail">
      <dl className="detail-list">
        {rows.map(([k, v]) => (
          <div key={k} className="detail-row">
            <dt>{k}</dt>
            <dd>{v}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
