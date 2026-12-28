import { useCallback, useEffect, useState, type FormEvent } from 'react';

import { apiClient } from '../api';
import type { ApiClient } from '../api/client';
import { ApiError } from '../api/client';
import type { CreateUserRequest, Role, UpdateUserRequest, User } from '../api/types';
import { ROLES } from '../api/types';
import { roleLabel } from '../permissions';

interface UsersPageProps {
  client?: ApiClient;
  /** Called when the current user's session was revoked server-side. */
  onSessionEnded?: () => void;
}

type LoadState =
  | { kind: 'loading' }
  | { kind: 'success'; users: User[] }
  | { kind: 'error'; message: string };

export function UsersPage({
  client = apiClient,
  onSessionEnded,
}: UsersPageProps) {
  const [state, setState] = useState<LoadState>({ kind: 'loading' });
  const [reloadKey, setReloadKey] = useState(0);
  const [notice, setNotice] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    client
      .listUsers()
      .then((users) => {
        if (!cancelled) setState({ kind: 'success', users });
      })
      .catch((cause: unknown) => {
        if (cancelled) return;
        const message = cause instanceof Error ? cause.message : String(cause);
        setState({ kind: 'error', message });
        if (cause instanceof ApiError && cause.status === 401) onSessionEnded?.();
      });
    return () => {
      cancelled = true;
    };
  }, [client, reloadKey, onSessionEnded]);

  const refresh = useCallback(() => setReloadKey((k) => k + 1), []);

  async function runAction(action: () => Promise<unknown>, message: string) {
    setActionError(null);
    setNotice(null);
    try {
      await action();
      setNotice(message);
      refresh();
    } catch (cause) {
      setActionError(cause instanceof Error ? cause.message : String(cause));
    }
  }

  return (
    <section className="page" aria-labelledby="users-heading">
      <h1 id="users-heading">Users</h1>
      {state.kind === 'loading' && (
        <p className="status-message" role="status">
          Loading users…
        </p>
      )}
      {state.kind === 'error' && (
        <div className="status-error" role="alert">
          <p>{state.message}</p>
          <button
            type="button"
            className="retry-button"
            onClick={() => {
              setState({ kind: 'loading' });
              refresh();
            }}
          >
            Retry
          </button>
        </div>
      )}
      {state.kind === 'success' && (
        <>
          {notice && <p className="form-notice" role="status">{notice}</p>}
          {actionError && (
            <p className="form-error" role="alert">
              {actionError}
            </p>
          )}
          <CreateUserForm
            client={client}
            onCreated={(u) => {
              setNotice(`User ${u.email} created.`);
              refresh();
            }}
            onError={setActionError}
          />
          <table className="data-table">
            <thead>
              <tr>
                <th>Name</th>
                <th>Email</th>
                <th>Role</th>
                <th>Status</th>
                <th>Actions</th>
              </tr>
            </thead>
            <tbody>
              {state.users.map((u) => (
                <UserRow
                  key={u.id}
                  user={u}
                  client={client}
                  onAction={runAction}
                />
              ))}
            </tbody>
          </table>
        </>
      )}
    </section>
  );
}

function CreateUserForm({
  client,
  onCreated,
  onError,
}: {
  client: ApiClient;
  onCreated: (user: User) => void;
  onError: (message: string | null) => void;
}) {
  const [open, setOpen] = useState(false);
  const [email, setEmail] = useState('');
  const [displayName, setDisplayName] = useState('');
  const [role, setRole] = useState<Role>('viewer');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    onError(null);
    setBusy(true);
    const req: CreateUserRequest = {
      email,
      display_name: displayName,
      role,
      password,
    };
    try {
      const user = await client.createUser(req);
      setOpen(false);
      setEmail('');
      setDisplayName('');
      setRole('viewer');
      setPassword('');
      onCreated(user);
    } catch (cause) {
      onError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  if (!open) {
    return (
      <button type="button" className="primary-button" onClick={() => setOpen(true)}>
        Add user
      </button>
    );
  }

  return (
    <form className="inline-form" onSubmit={onSubmit}>
      <h2>Add user</h2>
      <label>
        Name
        <input required value={displayName} onChange={(e) => setDisplayName(e.target.value)} />
      </label>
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
        Role
        <select value={role} onChange={(e) => setRole(e.target.value as Role)}>
          {ROLES.map((r) => (
            <option key={r} value={r}>
              {roleLabel(r)}
            </option>
          ))}
        </select>
      </label>
      <label>
        Temporary password (min 12 characters)
        <input
          type="password"
          required
          autoComplete="new-password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
        />
      </label>
      <div className="form-actions">
        <button type="submit" disabled={busy} className="primary-button">
          {busy ? 'Creating…' : 'Create'}
        </button>
        <button type="button" onClick={() => setOpen(false)}>
          Cancel
        </button>
      </div>
    </form>
  );
}

function UserRow({
  user,
  client,
  onAction,
}: {
  user: User;
  client: ApiClient;
  onAction: (action: () => Promise<unknown>, message: string) => Promise<void>;
}) {
  const [resetOpen, setResetOpen] = useState(false);
  const [newPassword, setNewPassword] = useState('');

  const patch = (req: UpdateUserRequest, message: string) =>
    onAction(() => client.updateUser(user.id, req), message);

  return (
    <>
      <tr>
        <td>{user.display_name}</td>
        <td>{user.email}</td>
        <td>
          <select
            aria-label={`Role for ${user.email}`}
            value={user.role}
            onChange={(e) =>
              void patch({ role: e.target.value as Role }, `Role updated for ${user.email}.`)
            }
          >
            {ROLES.map((r) => (
              <option key={r} value={r}>
                {roleLabel(r)}
              </option>
            ))}
          </select>
        </td>
        <td>{user.is_active ? 'Active' : 'Disabled'}</td>
        <td className="row-actions">
          <button
            type="button"
            onClick={() =>
              void patch(
                { is_active: !user.is_active },
                user.is_active
                  ? `${user.email} disabled.`
                  : `${user.email} enabled.`,
              )
            }
          >
            {user.is_active ? 'Disable' : 'Enable'}
          </button>
          <button type="button" onClick={() => setResetOpen((v) => !v)}>
            Reset password
          </button>
        </td>
      </tr>
      {resetOpen && (
        <tr>
          <td colSpan={5}>
            <form
              className="inline-form"
              onSubmit={(e) => {
                e.preventDefault();
                void patch(
                  { new_password: newPassword },
                  `Password reset for ${user.email}.`,
                ).then(() => {
                  setResetOpen(false);
                  setNewPassword('');
                });
              }}
            >
              <label>
                New password for {user.email} (min 12 characters)
                <input
                  type="password"
                  required
                  autoComplete="new-password"
                  value={newPassword}
                  onChange={(e) => setNewPassword(e.target.value)}
                />
              </label>
              <button type="submit" className="primary-button">
                Reset
              </button>
            </form>
          </td>
        </tr>
      )}
    </>
  );
}
