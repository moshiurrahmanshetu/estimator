import { useCallback, useState } from 'react';

import { apiClient } from './api';
import type { ApiClient } from './api/client';
import { AuthProvider, useAuth } from './auth';
import { Sidebar, type PageId } from './components/Sidebar';
import { TopBar } from './components/TopBar';
import { ChangePasswordPage } from './pages/ChangePasswordPage';
import { LoginPage } from './pages/LoginPage';
import { OrganizationPage } from './pages/OrganizationPage';
import { SetupPage } from './pages/SetupPage';
import { SystemStatusPage } from './pages/SystemStatusPage';
import { UsersPage } from './pages/UsersPage';
import { useTheme } from './theme';
import { canManageUsers } from './permissions';

const PAGE_TITLES: Record<PageId, string> = {
  status: 'System Status',
  users: 'Users',
  organization: 'Organization',
  password: 'Change Password',
};

function Shell({ client }: { client: ApiClient }) {
  const { session, logout, isDesktop } = useAuth();
  const { theme, toggleTheme } = useTheme();
  const [page, setPage] = useState<PageId>('status');

  const onSessionEnded = useCallback(() => {
    void logout();
  }, [logout]);

  if (session === null) {
    return <p className="status-message">Loading…</p>;
  }

  const role = session.user.role;
  const showUsers = canManageUsers(role);

  return (
    <div className="app-shell">
      <Sidebar
        page={page}
        onNavigate={setPage}
        showUsers={showUsers}
        isDesktop={isDesktop}
      />
      <div className="app-main">
        <TopBar
          title={PAGE_TITLES[page]}
          theme={theme}
          onToggleTheme={toggleTheme}
          userName={session.user.display_name}
          userEmail={session.user.email}
          orgName={session.organization.name}
          onLogout={() => void logout()}
        />
        <main className="app-content">
          {page === 'status' && <SystemStatusPage client={client} />}
          {page === 'users' && showUsers && (
            <UsersPage client={client} onSessionEnded={onSessionEnded} />
          )}
          {page === 'organization' && (
            <OrganizationPage client={client} onSessionEnded={onSessionEnded} />
          )}
          {page === 'password' && <ChangePasswordPage client={client} />}
        </main>
      </div>
    </div>
  );
}

function Gate({ client }: { client: ApiClient }) {
  const { phase, session } = useAuth();

  if (phase === 'loading') {
    return (
      <div className="auth-page">
        <p className="status-message" role="status">
          Loading…
        </p>
      </div>
    );
  }
  if (phase === 'setup') {
    return <SetupPage client={client} />;
  }
  if (phase === 'login' || session === null) {
    return <LoginPage client={client} />;
  }
  return <Shell client={client} />;
}

export default function App({ client = apiClient }: { client?: ApiClient }) {
  return (
    <AuthProvider client={client}>
      <Gate client={client} />
    </AuthProvider>
  );
}
