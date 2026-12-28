import { useCallback, useEffect, useState, type FormEvent } from 'react';

import { apiClient } from '../api';
import { ApiError, type ApiClient } from '../api/client';
import type { Client, ClientInput } from '../api/types';
import { canArchiveProjects, canEditProjects } from '../permissions';
import { useAuth } from '../auth';
import { unixToDateInput } from '../format';

interface ClientsPageProps {
  client?: ApiClient;
  onSessionEnded?: () => void;
}

function ClientForm({
  initial,
  busy,
  onSubmit,
  onCancel,
}: {
  initial: Client | null;
  busy: boolean;
  onSubmit: (input: ClientInput, version: number | null) => Promise<void>;
  onCancel: () => void;
}) {
  const [name, setName] = useState(initial?.name ?? '');
  const [company, setCompany] = useState(initial?.company ?? '');
  const [phone, setPhone] = useState(initial?.phone ?? '');
  const [email, setEmail] = useState(initial?.email ?? '');
  const [address, setAddress] = useState(initial?.address ?? '');
  const [notes, setNotes] = useState(initial?.notes ?? '');
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [formError, setFormError] = useState<string | null>(null);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setFormError(null);
    setErrors({});
    const input: ClientInput = {
      name,
      company: company || null,
      phone: phone || null,
      email: email || null,
      address: address || null,
      notes: notes || null,
    };
    try {
      await onSubmit(input, initial?.version ?? null);
    } catch (cause) {
      if (cause instanceof ApiError && cause.body?.fields) {
        const map: Record<string, string> = {};
        for (const f of cause.body.fields) map[f.field] = f.message;
        setErrors(map);
      }
      setFormError(cause instanceof Error ? cause.message : String(cause));
    }
  }

  const err = (f: string) =>
    errors[f] ? <span className="field-error">{errors[f]}</span> : null;

  return (
    <form className="auth-card entity-form" onSubmit={submit}>
      {formError && (
        <p className="form-error" role="alert">
          {formError}
        </p>
      )}
      <label>
        Name *
        <input required value={name} onChange={(e) => setName(e.target.value)} />
        {err('name')}
      </label>
      <label>
        Company
        <input value={company} onChange={(e) => setCompany(e.target.value)} />
        {err('company')}
      </label>
      <label>
        Phone
        <input value={phone} onChange={(e) => setPhone(e.target.value)} />
        {err('phone')}
      </label>
      <label>
        Email
        <input type="email" value={email} onChange={(e) => setEmail(e.target.value)} />
        {err('email')}
      </label>
      <label>
        Address
        <input value={address} onChange={(e) => setAddress(e.target.value)} />
        {err('address')}
      </label>
      <label>
        Notes
        <textarea value={notes} onChange={(e) => setNotes(e.target.value)} rows={3} />
        {err('notes')}
      </label>
      <div className="form-actions">
        <button type="submit" className="primary-button" disabled={busy}>
          {busy ? 'Saving…' : initial ? 'Save changes' : 'Create client'}
        </button>
        <button type="button" className="link-button" onClick={onCancel} disabled={busy}>
          Cancel
        </button>
      </div>
    </form>
  );
}

function ClientDetail({
  record,
  canEdit,
  canArchive,
  busy,
  onEdit,
  onArchiveToggle,
  onBack,
}: {
  record: Client;
  canEdit: boolean;
  canArchive: boolean;
  busy: boolean;
  onEdit: () => void;
  onArchiveToggle: () => void;
  onBack: () => void;
}) {
  const rows: [string, string][] = [
    ['Name', record.name],
    ['Company', record.company ?? '—'],
    ['Phone', record.phone ?? '—'],
    ['Email', record.email ?? '—'],
    ['Address', record.address ?? '—'],
    ['Notes', record.notes ?? '—'],
    ['Status', record.is_archived ? 'Archived' : 'Active'],
    ['Created', unixToDateInput(record.created_at)],
    ['Updated', unixToDateInput(record.updated_at)],
  ];
  return (
    <div className="auth-card entity-detail">
      <h2>{record.name}</h2>
      <dl className="detail-list">
        {rows.map(([k, v]) => (
          <div key={k} className="detail-row">
            <dt>{k}</dt>
            <dd>{v}</dd>
          </div>
        ))}
      </dl>
      <div className="form-actions">
        <button type="button" className="link-button" onClick={onBack}>
          ← Back to list
        </button>
        {canEdit && (
          <button type="button" className="primary-button" onClick={onEdit}>
            Edit
          </button>
        )}
        {canArchive && (
          <button
            type="button"
            className="link-button"
            onClick={onArchiveToggle}
            disabled={busy}
          >
            {record.is_archived ? 'Restore' : 'Archive'}
          </button>
        )}
      </div>
    </div>
  );
}

export function ClientsPage({ client = apiClient, onSessionEnded }: ClientsPageProps) {
  const { session } = useAuth();
  const role = session?.user.role;
  const canEdit = role ? canEditProjects(role) : false;
  const canArchive = role ? canArchiveProjects(role) : false;

  const [items, setItems] = useState<Client[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = useState('');
  const [includeArchived, setIncludeArchived] = useState(false);
  const [viewing, setViewing] = useState<Client | null>(null);
  const [editing, setEditing] = useState<Client | 'new' | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const load = useCallback(() => {
    client
      .listClients(search || undefined, includeArchived)
      .then((list) => {
        setItems(list);
        setError(null);
      })
      .catch((cause: unknown) => {
        setError(cause instanceof Error ? cause.message : String(cause));
        onSessionEnded?.();
      })
      .finally(() => setLoading(false));
  }, [client, search, includeArchived, onSessionEnded]);

  useEffect(() => {
    const t = setTimeout(load, search ? 250 : 0);
    return () => clearTimeout(t);
  }, [load, search]);

  async function save(input: ClientInput, version: number | null) {
    setBusy(true);
    setNotice(null);
    try {
      if (version === null) {
        await client.createClient(input);
        setNotice('Client created.');
      } else if (editing && editing !== 'new') {
        await client.updateClient(editing.id, { ...input, version });
        setNotice('Client updated.');
      }
      setEditing(null);
      load();
    } finally {
      setBusy(false);
    }
  }

  async function archiveToggle(record: Client) {
    setBusy(true);
    setNotice(null);
    try {
      const updated = record.is_archived
        ? await client.restoreClient(record.id)
        : await client.archiveClient(record.id);
      setNotice(updated.is_archived ? 'Client archived.' : 'Client restored.');
      if (viewing?.id === record.id) setViewing(updated);
      load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  if (editing !== null) {
    return (
      <section className="page" aria-labelledby="client-form-heading">
        <h1 id="client-form-heading">
          {editing === 'new' ? 'New Client' : 'Edit Client'}
        </h1>
        <ClientForm
          initial={editing === 'new' ? null : editing}
          busy={busy}
          onSubmit={save}
          onCancel={() => setEditing(null)}
        />
      </section>
    );
  }

  if (viewing !== null) {
    return (
      <section className="page" aria-labelledby="client-detail-heading">
        <h1 id="client-detail-heading">Client</h1>
        <ClientDetail
          record={viewing}
          canEdit={canEdit}
          canArchive={canArchive}
          busy={busy}
          onEdit={() => setEditing(viewing)}
          onArchiveToggle={() => void archiveToggle(viewing)}
          onBack={() => {
            setViewing(null);
            load();
          }}
        />
      </section>
    );
  }

  return (
    <section className="page" aria-labelledby="clients-heading">
      <div className="page-header">
        <h1 id="clients-heading">Clients</h1>
        {canEdit && (
          <button type="button" className="primary-button" onClick={() => setEditing('new')}>
            New client
          </button>
        )}
      </div>
      {notice && (
        <p className="form-notice" role="status">
          {notice}
        </p>
      )}
      <div className="filter-bar">
        <input
          type="search"
          placeholder="Search name, company, phone, email…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          aria-label="Search clients"
        />
        <label className="checkbox-label">
          <input
            type="checkbox"
            checked={includeArchived}
            onChange={(e) => setIncludeArchived(e.target.checked)}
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
        <table className="data-table">
          <thead>
            <tr>
              <th>Name</th>
              <th>Company</th>
              <th>Phone</th>
              <th>Email</th>
              <th>Status</th>
              <th>Updated</th>
              <th>Actions</th>
            </tr>
          </thead>
          <tbody>
            {items.length === 0 && (
              <tr>
                <td colSpan={7} className="status-message">
                  No clients found.
                </td>
              </tr>
            )}
            {items.map((c) => (
              <tr key={c.id}>
                <td>
                  <button type="button" className="link-button" onClick={() => setViewing(c)}>
                    {c.name}
                  </button>
                </td>
                <td>{c.company ?? '—'}</td>
                <td>{c.phone ?? '—'}</td>
                <td>{c.email ?? '—'}</td>
                <td>{c.is_archived ? 'Archived' : 'Active'}</td>
                <td>{unixToDateInput(c.updated_at)}</td>
                <td className="row-actions">
                  {canEdit && (
                    <button type="button" className="link-button" onClick={() => setEditing(c)}>
                      Edit
                    </button>
                  )}
                  {canArchive && (
                    <button
                      type="button"
                      className="link-button"
                      onClick={() => void archiveToggle(c)}
                      disabled={busy}
                    >
                      {c.is_archived ? 'Restore' : 'Archive'}
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
