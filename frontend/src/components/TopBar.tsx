import type { Theme } from '../theme';

interface TopBarProps {
  title: string;
  theme: Theme;
  onToggleTheme: () => void;
  userName: string;
  userEmail: string;
  orgName: string;
  onLogout: () => void;
}

export function TopBar({
  title,
  theme,
  onToggleTheme,
  userName,
  userEmail,
  orgName,
  onLogout,
}: TopBarProps) {
  return (
    <header className="topbar">
      <div className="topbar-title">{title}</div>
      <div className="topbar-right">
        <span className="topbar-user" title={userEmail}>
          {userName} · {orgName}
        </span>
        <button type="button" className="theme-toggle" onClick={onToggleTheme}>
          {theme === 'light' ? 'Dark' : 'Light'}
        </button>
        <button type="button" className="theme-toggle" onClick={onLogout}>
          Sign out
        </button>
      </div>
    </header>
  );
}
