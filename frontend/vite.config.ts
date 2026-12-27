import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

// __API_MODE__ is a build-time constant: 'http' for the web build,
// 'tauri' for the desktop build. Components never choose the transport.
export default defineConfig(({ mode }) => ({
  plugins: [react()],
  define: {
    __API_MODE__: JSON.stringify(mode === 'desktop' ? 'tauri' : 'http'),
  },
  server: {
    port: 5173,
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:8080',
        changeOrigin: true,
      },
    },
  },
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: './src/test/setup.ts',
    css: false,
  },
}));
