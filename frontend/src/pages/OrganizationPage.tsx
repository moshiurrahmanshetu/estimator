import { useCallback, useEffect, useState, type FormEvent } from 'react';

import { apiClient } from '../api';
import type { ApiClient } from '../api/client';
import type { Organization, UpdateOrganizationRequest } from '../api/types';
import { canManageOrganization } from '../permissions';
import { useAuth } from '../auth';

interface OrganizationPageProps {
  client?: ApiClient;
  onSessionEnded?: () => void;
}

export function OrganizationPage({
  client = apiClient,
  onSessionEnded,
}: OrganizationPageProps) {
  const { session } = useAuth();
  const canEdit = session ? canManageOrganization(session.user.role) : false;

  const [org, setOrg] = useState<Organization | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [name, setName] = useState('');
  const [address, setAddress] = useState('');
  const [phone, setPhone] = useState('');
  const [currency, setCurrency] = useState('');
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => {
    return client
      .getOrganization()
      .then((o) => {
        setOrg(o);
        setName(o.name);
        setAddress(o.address ?? '');
        setPhone(o.phone ?? '');
        setCurrency(o.currency_code ?? 'BDT');
        setDirty(false);
        setError(null);
      })
      .catch((cause: unknown) => {
        setError(cause instanceof Error ? cause.message : String(cause));
        onSessionEnded?.();
      })
      .finally(() => setLoading(false));
  }, [client, onSessionEnded]);

  useEffect(() => {
    let cancelled = false;
    client
      .getOrganization()
      .then((o) => {
        if (cancelled) return;
        setOrg(o);
        setName(o.name);
        setAddress(o.address ?? '');
        setPhone(o.phone ?? '');
        setCurrency(o.currency_code ?? 'BDT');
        setDirty(false);
      })
      .catch((cause: unknown) => {
        if (cancelled) return;
        setError(cause instanceof Error ? cause.message : String(cause));
        onSessionEnded?.();
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [client, onSessionEnded]);

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    setNotice(null);
    const req: UpdateOrganizationRequest = {
      name,
      address: address || null,
      phone: phone || null,
      currency_code: currency.trim().toUpperCase() || null,
    };
    try {
      const updated = await client.updateOrganization(req);
      setOrg(updated);
      setDirty(false);
      setNotice('Organization updated.');
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="page" aria-labelledby="org-heading">
      <h1 id="org-heading">Organization</h1>
      {loading && (
        <p className="status-message" role="status">
          Loading…
        </p>
      )}
      {error && (
        <div className="status-error" role="alert">
          <p>{error}</p>
          <button type="button" className="retry-button" onClick={() => void load()}>
            Retry
          </button>
        </div>
      )}
      {!loading && !error && org && (
        <form className="auth-card org-form" onSubmit={onSubmit}>
          {notice && (
            <p className="form-notice" role="status">
              {notice}
            </p>
          )}
          <label>
            Name
            <input
              required
              value={name}
              disabled={!canEdit}
              onChange={(e) => {
                setName(e.target.value);
                setDirty(true);
              }}
            />
          </label>
          <label>
            Address
            <input
              value={address}
              disabled={!canEdit}
              onChange={(e) => {
                setAddress(e.target.value);
                setDirty(true);
              }}
            />
          </label>
          <label>
            Phone
            <input
              value={phone}
              disabled={!canEdit}
              onChange={(e) => {
                setPhone(e.target.value);
                setDirty(true);
              }}
            />
          </label>
          <label>
            Currency (ISO 4217)
            <input
              value={currency}
              disabled={!canEdit}
              maxLength={3}
              placeholder="BDT"
              onChange={(e) => {
                setCurrency(e.target.value);
                setDirty(true);
              }}
            />
          </label>
          {canEdit ? (
            <button type="submit" className="primary-button" disabled={busy || !dirty}>
              {busy ? 'Saving…' : 'Save changes'}
            </button>
          ) : (
            <p className="status-message">
              Only a Company Admin can edit organization details.
            </p>
          )}
        </form>
      )}
    </section>
  );
}
