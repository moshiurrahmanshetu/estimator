import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react';

import { apiClient } from './api';
import type { ApiClient } from './api/client';
import type { AuthStateResponse, LoginRequest, SessionInfo } from './api/types';

export type AuthPhase = 'loading' | 'setup' | 'login' | 'ready';

export interface AuthContextValue {
  phase: AuthPhase;
  session: SessionInfo | null;
  /** True on the desktop build (enables setup + recovery-key flows). */
  isDesktop: boolean;
  error: string | null;
  login: (req: LoginRequest) => Promise<void>;
  logout: () => Promise<void>;
  /** Re-read auth state (e.g. after setup completes). */
  refresh: () => Promise<void>;
  /** Called by the setup page with the new session. */
  acceptSession: (session: SessionInfo) => void;
  clearError: () => void;
}

const AuthContext = createContext<AuthContextValue | null>(null);

function phaseOf(state: AuthStateResponse): AuthPhase {
  if (state.needs_setup) return 'setup';
  return state.session ? 'ready' : 'login';
}

export function AuthProvider({
  client = apiClient,
  children,
}: {
  client?: ApiClient;
  children: ReactNode;
}) {
  const [phase, setPhase] = useState<AuthPhase>('loading');
  const [session, setSession] = useState<SessionInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    const state = await client.getAuthState();
    setSession(state.session);
    setPhase(phaseOf(state));
  }, [client]);

  useEffect(() => {
    let cancelled = false;
    client
      .getAuthState()
      .then((state) => {
        if (cancelled) return;
        setSession(state.session);
        setPhase(phaseOf(state));
      })
      .catch((cause: unknown) => {
        if (cancelled) return;
        setError(cause instanceof Error ? cause.message : String(cause));
        setPhase('login');
      });
    return () => {
      cancelled = true;
    };
  }, [client]);

  const login = useCallback(
    async (req: LoginRequest) => {
      setError(null);
      try {
        const s = await client.login(req);
        setSession(s);
        setPhase('ready');
      } catch (cause) {
        setError(cause instanceof Error ? cause.message : String(cause));
        throw cause;
      }
    },
    [client],
  );

  const logout = useCallback(async () => {
    try {
      await client.logout();
    } finally {
      setSession(null);
      setPhase('login');
    }
  }, [client]);

  const acceptSession = useCallback((s: SessionInfo) => {
    setSession(s);
    setPhase('ready');
  }, []);

  const clearError = useCallback(() => setError(null), []);

  const value = useMemo<AuthContextValue>(
    () => ({
      phase,
      session,
      isDesktop: __API_MODE__ === 'tauri',
      error,
      login,
      logout,
      refresh,
      acceptSession,
      clearError,
    }),
    [phase, session, error, login, logout, refresh, acceptSession, clearError],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthContextValue {
  const ctx = useContext(AuthContext);
  if (ctx === null) {
    throw new Error('useAuth must be used inside AuthProvider');
  }
  return ctx;
}
