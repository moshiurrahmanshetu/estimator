import { useCallback, useState } from 'react';

import { apiClient } from './api';
import type { ApiClient } from './api/client';
import { AuthProvider, useAuth } from './auth';
import { Sidebar, type PageId } from './components/Sidebar';
import { TopBar } from './components/TopBar';
import { ChangePasswordPage } from './pages/ChangePasswordPage';
import { ClientsPage } from './pages/ClientsPage';
import { DashboardPage } from './pages/DashboardPage';
import { LoginPage } from './pages/LoginPage';
import { OrganizationPage } from './pages/OrganizationPage';
import { ProjectDetailPage } from './pages/ProjectDetailPage';
import { ProjectsPage } from './pages/ProjectsPage';
import { SetupPage } from './pages/SetupPage';
import { SystemStatusPage } from './pages/SystemStatusPage';
import { UsersPage } from './pages/UsersPage';
import { useTheme } from './theme';
import { canEditProjects, canManageUsers } from './permissions';

const PAGE_TITLES: Record<PageId, string> = {
  dashboard: 'Dashboard',
  clients: 'Clients',
  projects: 'Projects',
  'project-detail': 'Project',
  status: 'System Status',
  users: 'Users',
  organization: 'Organization',
  password: 'Change Password',
};

function Shell({ client }: { client: ApiClient }) {
  const { session, logout, isDesktop } = useAuth();
  const { theme, toggleTheme } = useTheme();
  const [page, setPage] = useState<PageId>('dashboard');
  // `null` projectId inside the detail view means "create new".
  const [projectView, setProjectView] = useState<{ id: string | null } | null>(null);

  const onSessionEnded = useCallback(() => {
    void logout();
  }, [logout]);

  const openProject = useCallback((id: string | null) => {
    setProjectView({ id });
    setPage('project-detail');
  }, []);

  const closeProject = useCallback(() => {
    setProjectView(null);
    setPage('projects');
  }, []);

  if (session === null) {
    return <p className="status-message">Loading…</p>;
  }

  const role = session.user.role;
  const showUsers = canManageUsers(role);
  const canEdit = canEditProjects(role);

  return (
    <div className="app-shell">
      <Sidebar
        page={page}
        onNavigate={(p) => {
          setPage(p);
          if (p !== 'project-detail') setProjectView(null);
        }}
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
          {page === 'dashboard' && (
            <DashboardPage
              client={client}
              onSessionEnded={onSessionEnded}
              onOpenProject={openProject}
            />
          )}
          {page === 'clients' && (
            <ClientsPage client={client} onSessionEnded={onSessionEnded} />
          )}
          {page === 'projects' && (
            <ProjectsPage
              client={client}
              onSessionEnded={onSessionEnded}
              onOpenProject={openProject}
              onNewProject={canEdit ? () => openProject(null) : undefined}
            />
          )}
          {page === 'project-detail' && projectView !== null && (
            <ProjectDetailPage
              client={client}
              projectId={projectView.id}
              onBack={closeProject}
              onSaved={(p) => {
                if (projectView.id === null) openProject(p.id);
              }}
              onSessionEnded={onSessionEnded}
            />
          )}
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
