import { apiClient } from './api';
import type { ApiClient } from './api/client';
import { Sidebar } from './components/Sidebar';
import { TopBar } from './components/TopBar';
import { SystemStatusPage } from './pages/SystemStatusPage';
import { useTheme } from './theme';

export default function App({ client = apiClient }: { client?: ApiClient }) {
  const { theme, toggleTheme } = useTheme();

  return (
    <div className="app-shell">
      <Sidebar />
      <div className="app-main">
        <TopBar theme={theme} onToggleTheme={toggleTheme} />
        <main className="app-content">
          <SystemStatusPage client={client} />
        </main>
      </div>
    </div>
  );
}
