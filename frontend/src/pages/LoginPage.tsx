import { useState, type FormEvent } from 'react';

import { apiClient } from '../api';
import type { ApiClient } from '../api/client';
import { useAuth } from '../auth';

interface LoginPageProps {
  client?: ApiClient;
}

type Mode = 'login' | 'recovery';

export function LoginPage({ client = apiClient }: LoginPageProps) {
  const { login, isDesktop, error } = useAuth();
  const [mode, setMode] = useState<Mode>('login');
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setLocalError(null);
    try {
      await login({ email, password });
    } catch {
      // Error is surfaced via the auth context; keep the form values.
    } finally {
      setBusy(false);
    }
  }

  const shownError = localError ?? error;

  return (
    <div className="auth-page">
      <form className="auth-card" onSubmit={onSubmit}>
        <h1>{mode === 'login' ? 'Sign in' : 'Reset password'}</h1>
        {mode === 'login' ? (
          <>
            <label>
              Email
              <input
                type="email"
                required
                autoComplete="username"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
              />
            </label>
            <label>
              Password
              <input
                type="password"
                required
                autoComplete="current-password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />
            </label>
            <button type="submit" disabled={busy}>
              {busy ? 'Signing in…' : 'Sign in'}
            </button>
            {isDesktop && (
              <button
                type="button"
                className="link-button"
                onClick={() => {
                  setMode('recovery');
                  setLocalError(null);
                }}
              >
                Forgot password? Use recovery key
              </button>
            )}
          </>
        ) : (
          <RecoveryResetForm
            client={client}
            initialEmail={email}
            onDone={() => setMode('login')}
            onError={setLocalError}
          />
        )}
        {shownError && (
          <p className="form-error" role="alert">
            {shownError}
          </p>
        )}
      </form>
    </div>
  );
}

function RecoveryResetForm({
  client,
  initialEmail,
  onDone,
  onError,
}: {
  client: ApiClient;
  initialEmail: string;
  onDone: () => void;
  onError: (message: string | null) => void;
}) {
  const [email, setEmail] = useState(initialEmail);
  const [recoveryKey, setRecoveryKey] = useState('');
  const [newPassword, setNewPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [busy, setBusy] = useState(false);
  const [newKey, setNewKey] = useState<string | null>(null);

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    onError(null);
    if (newPassword !== confirm) {
      onError('passwords do not match');
      return;
    }
    setBusy(true);
    try {
      const result = await client.resetPasswordWithRecoveryKey({
        email,
        recovery_key: recoveryKey,
        new_password: newPassword,
      });
      setNewKey(result.recovery_key);
    } catch (cause) {
      onError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  if (newKey !== null) {
    return (
      <div role="status">
        <p>Password updated. A new recovery key was issued — store it safely:</p>
        <p className="recovery-key">{newKey}</p>
        <button type="button" onClick={onDone}>
          Back to sign in
        </button>
      </div>
    );
  }

  return (
    <form onSubmit={onSubmit}>
      <label>
        Email
        <input
          type="email"
          required
          value={email}
          onChange={(e) => setEmail(e.target.value)}
        />
      </label>
      <label>
        Recovery key
        <input
          type="text"
          required
          autoComplete="off"
          value={recoveryKey}
          onChange={(e) => setRecoveryKey(e.target.value)}
          placeholder="XXXX-XXXXX-XXXXX-XXXXX-XXXXX"
        />
      </label>
      <label>
        New password (min 12 characters)
        <input
          type="password"
          required
          autoComplete="new-password"
          value={newPassword}
          onChange={(e) => setNewPassword(e.target.value)}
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
      <button type="submit" disabled={busy}>
        {busy ? 'Resetting…' : 'Reset password'}
      </button>
      <button type="button" className="link-button" onClick={onDone}>
        Back to sign in
      </button>
    </form>
  );
}
