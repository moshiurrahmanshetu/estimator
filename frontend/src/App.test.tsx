import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';

import App from './App';
import { mockClient, testSession, LOGGED_OUT } from './test/mockClient';
import type { AuthStateResponse } from './api/types';
import { canManageOrganization, canManageUsers, roleLabel } from './permissions';
import { ROLES } from './api/types';

describe('permissions helpers', () => {
  it('mirror the core permission matrix', () => {
    for (const role of ROLES) {
      const isAdmin = role === 'company_admin';
      expect(canManageUsers(role)).toBe(isAdmin);
      expect(canManageOrganization(role)).toBe(isAdmin);
    }
  });

  it('labels every role', () => {
    expect(roleLabel('company_admin')).toBe('Company Admin');
    expect(roleLabel('project_manager')).toBe('Project Manager');
  });
});

describe('App auth gate', () => {
  it('shows the login screen when there is no session', async () => {
    render(<App client={mockClient({ getAuthState: async () => LOGGED_OUT })} />);
    expect(await screen.findByRole('heading', { name: 'Sign in' })).toBeInTheDocument();
    expect(screen.queryByText('System Status')).not.toBeInTheDocument();
  });

  it('shows the app shell after login', async () => {
    const user = userEvent.setup();
    const client = mockClient({
      getAuthState: async (): Promise<AuthStateResponse> => LOGGED_OUT,
      login: async () => testSession('company_admin'),
    });
    render(<App client={client} />);

    await screen.findByRole('heading', { name: 'Sign in' });
    await user.type(screen.getByLabelText('Email'), 'admin@example.com');
    await user.type(screen.getByLabelText('Password'), 'correct horse battery');
    await user.click(screen.getByRole('button', { name: 'Sign in' }));

    expect(
      await screen.findByRole('heading', { name: 'Dashboard' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Users')).toBeInTheDocument();
  });

  it('shows setup on desktop first run (needs_setup)', async () => {
    const client = mockClient({
      getAuthState: async (): Promise<AuthStateResponse> => ({
        needs_setup: true,
        session: null,
      }),
    });
    render(<App client={client} />);
    expect(
      await screen.findByRole('heading', { name: 'Set up your organization' }),
    ).toBeInTheDocument();
  });

  it('hides admin navigation for non-admin roles', async () => {
    const client = mockClient({
      getAuthState: async (): Promise<AuthStateResponse> => ({
        needs_setup: false,
        session: testSession('viewer'),
      }),
    });
    render(<App client={client} />);
    await screen.findByRole('heading', { name: 'Dashboard' });
    expect(screen.queryByText('Users')).not.toBeInTheDocument();
    expect(screen.getByText('Organization')).toBeInTheDocument();
  });
});
