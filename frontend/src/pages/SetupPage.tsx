import { useState, type FormEvent } from 'react';

import { apiClient } from '../api';
import type { ApiClient } from '../api/client';
import type { SessionInfo } from '../api/types';
import { useAuth } from '../auth';

interface SetupPageProps {
  client?: ApiClient;
}

/** Desktop first-run setup: organization + first Company Admin. */
export function SetupPage({ client = apiClient }: SetupPageProps) {
  const { acceptSession } = useAuth();
  const [orgName, setOrgName] = useState('');
  const [address, setAddress] = useState('');
  const [phone, setPhone] = useState('');
  const [adminName, setAdminName] = useState('');
  const [adminEmail, setAdminEmail] = useState('');
  const [adminPassword, setAdminPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<{ session: SessionInfo; recoveryKey: string } | null>(null);

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    if (adminPassword !== confirm) {
      setError('passwords do not match');
      return;
    }
    setBusy(true);
    try {
      const result = await client.setupOrganization({
        organization_name: orgName,
        address: address || null,
        phone: phone || null,
        admin_name: adminName,
        admin_email: adminEmail,
        admin_password: adminPassword,
      });
      setResult({ session: result.session, recoveryKey: result.recovery_key });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
      setBusy(false);
    }
  }

  if (result !== null) {
    return (
      <div className="auth-page">
        <div className="auth-card" role="status">
          <h1>Save your recovery key</h1>
          <p>
            This key lets you reset the admin password offline if it is ever
            forgotten. It is shown only once — store it somewhere safe.
          </p>
          <p className="recovery-key">{result.recoveryKey}</p>
          <button type="button" onClick={() => acceptSession(result.session)}>
            I have saved it — continue
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="auth-page">
      <form className="auth-card" onSubmit={onSubmit}>
        <h1>Set up your organization</h1>
        <p className="status-message">
          First run: create the organization and its first Company Admin.
        </p>
        <label>
          Organization name
          <input
            required
            value={orgName}
            onChange={(e) => setOrgName(e.target.value)}
          />
        </label>
        <label>
          Address (optional)
          <input value={address} onChange={(e) => setAddress(e.target.value)} />
        </label>
        <label>
          Phone (optional)
          <input value={phone} onChange={(e) => setPhone(e.target.value)} />
        </label>
        <label>
          Admin name
          <input
            required
            value={adminName}
            onChange={(e) => setAdminName(e.target.value)}
          />
        </label>
        <label>
          Admin email
          <input
            type="email"
            required
            autoComplete="username"
            value={adminEmail}
            onChange={(e) => setAdminEmail(e.target.value)}
          />
        </label>
        <label>
          Password (min 12 characters)
          <input
            type="password"
            required
            autoComplete="new-password"
            value={adminPassword}
            onChange={(e) => setAdminPassword(e.target.value)}
          />
        </label>
        <label>
          Confirm password
          <input
            type="password"
            required
            autoComplete="new-password"
            value={confirm}
            onChange={(e) => setConfirm(e.target.value)}
          />
        </label>
        <button type="submit" disabled={busy}>
          {busy ? 'Creating…' : 'Create organization'}
        </button>
        {error && (
          <p className="form-error" role="alert">
            {error}
          </p>
        )}
      </form>
    </div>
  );
}
