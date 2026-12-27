export function Sidebar() {
  return (
    <aside className="sidebar">
      <div className="sidebar-brand">Estimator</div>
      <nav className="sidebar-nav" aria-label="Primary">
        <a className="sidebar-link is-active" href="#/system-status">
          System Status
        </a>
      </nav>
    </aside>
  );
}
