import { useState, type FormEvent } from 'react';

import { apiClient } from '../api';
import type { ApiClient } from '../api/client';

interface ChangePasswordPageProps {
  client?: ApiClient;
  onDone?: () => void;
}

/** Everyone can change their own password. */
export function ChangePasswordPage({
  client = apiClient,
  onDone,
}: ChangePasswordPageProps) {
  const [current, setCurrent] = useState('');
  const [next, setNext] = useState('');
  const [confirm, setConfirm] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState(false);

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    if (next !== confirm) {
      setError('passwords do not match');
      return;
    }
    setBusy(true);
    try {
      await client.changePassword({
        current_password: current,
        new_password: next,
      });
      setDone(true);
      setCurrent('');
      setNext('');
      setConfirm('');
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="page" aria-labelledby="password-heading">
      <h1 id="password-heading">Change password</h1>
      {done ? (
        <div role="status">
          <p>Password changed.</p>
          {onDone && (
            <button type="button" className="primary-button" onClick={onDone}>
              Back
            </button>
          )}
        </div>
      ) : (
        <form className="auth-card" onSubmit={onSubmit}>
          <label>
            Current password
            <input
              type="password"
              required
              autoComplete="current-password"
              value={current}
              onChange={(e) => setCurrent(e.target.value)}
            />
          </label>
          <label>
            New password (min 12 characters)
            <input
              type="password"
              required
              autoComplete="new-password"
              value={next}
              onChange={(e) => setNext(e.target.value)}
            />
          </label>
          <label>
            Confirm new password
            <input
              type="password"
              required
              autoComplete="new-password"
              value={confirm}
              onChange={(e) => setConfirm(e.target.value)}
            />
          </label>
          <button type="submit" className="primary-button" disabled={busy}>
            {busy ? 'Saving…' : 'Change password'}
          </button>
          {error && (
            <p className="form-error" role="alert">
              {error}
            </p>
          )}
        </form>
      )}
    </section>
  );
}
