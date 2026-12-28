export type PageId =
  | 'dashboard'
  | 'clients'
  | 'projects'
  | 'project-detail'
  | 'status'
  | 'users'
  | 'organization'
  | 'password';

interface SidebarProps {
  page: PageId;
  onNavigate: (page: PageId) => void;
  showUsers: boolean;
  isDesktop: boolean;
}

export function Sidebar({
  page,
  onNavigate,
  showUsers,
  isDesktop,
}: SidebarProps) {
  const link = (id: PageId, label: string) => (
    <button
      key={id}
      type="button"
      className={`sidebar-link${page === id ? ' is-active' : ''}`}
      onClick={() => onNavigate(id)}
    >
      {label}
    </button>
  );

  return (
    <aside className="sidebar">
      <div className="sidebar-brand">Estimator</div>
      <nav className="sidebar-nav" aria-label="Primary">
        {link('dashboard', 'Dashboard')}
        {link('clients', 'Clients')}
        {link('projects', 'Projects')}
        {link('status', 'System Status')}
        {showUsers && link('users', 'Users')}
        {link('organization', 'Organization')}
        {link('password', 'Change Password')}
      </nav>
      {isDesktop && <div className="sidebar-footer">Desktop (offline)</div>}
    </aside>
  );
}
