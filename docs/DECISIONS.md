# Technology decisions

All versions are current stable releases, resolved from the committed lockfiles
(`Cargo.lock`, `frontend/package-lock.json`).

## Phase 2 additions (authentication, organizations, users, roles)

| Component | Version | Why |
|---|---|---|
| argon2 | 0.5.3 | Argon2id password hashing (PHC strings), shared by server + desktop via `crates/core` |
| sha2 | 0.10.9 | SHA-256 for session-token and recovery-key hashing (tokens/keys have high entropy; fast hash is appropriate) |
| base64 | 0.22.1 | URL-safe base64 for session/CSRF tokens |
| uuid | 1.30.0 (`v7` feature) | UUIDv7 primary keys, UTC-ordered |
| rand_core / getrandom | 0.6.x / 0.3-0.4 | CSPRNG (`OsRng`) for tokens, salts, recovery keys |
| rpassword | 7.5.5 | Hidden interactive password prompt for `estimator-server create-org` (dev-dependency of the server binary) |

Phase 2 design notes:

- Sessions are server-side rows (`sessions` table) storing only the SHA-256
  hash of a 256-bit token; the raw token lives only in an HttpOnly cookie.
- CSRF uses the synchronizer pattern: a per-session token returned in
  `SessionInfo.csrf_token` and required as `X-CSRF-Token` on mutations.
- Roles/permissions are defined once in `crates/core::permissions` and
  enforced in Axum extractors/handlers and Tauri commands — never only in UI.
- Desktop holds its session in process memory (`Mutex<Option<SessionInfo>>`);
  closing the app logs out. SQLite stores a recovery-key hash on the
  organization row; password reset rotates the key.
- Timestamps are unix-epoch INTEGERs (UTC) in both dialects.

## Phase 2 fix additions (desktop startup resilience)

| Component | Version | Why |
|---|---|---|
| tauri-plugin-single-instance | 2.5.5 | A second launch focuses the existing window instead of racing WebView2 user-data creation (which panicked with `ERROR_BUSY`/`0x800700AA`) |
| sysinfo | 0.40.5 | Enumerate processes to terminate orphaned `msedgewebview2.exe` children that keep the WebView2 user-data folder locked after a killed/crashed run |
| rfd | 0.18.0 | Native error dialog shown on startup failure (release build has no console) |
| rand_core (`getrandom` feature) | 0.6.x | Explicit feature so `OsRng` is available regardless of which workspace member is built |

Phase 2 fix design notes:

- The desktop main window is created in the Tauri `setup` hook (the
  `windows` array in `tauri.conf.json` is empty) so WebView2 creation
  failures are handled errors, not panics.
- Startup failures are never silent: `startup::install_panic_hook`,
  `fatal_startup_error`, and the `.run()` error path all append to
  `startup.log` in the app-data dir and show a native dialog.
- `cleanup_orphaned_webview_processes` only runs when no
  `estimator-desktop.exe` process exists, and only kills WebView2 processes
  whose command line references this app's `EBWebView` folder.

### Phase 1 components

## Backend / workspace

| Component | Version | Why |
|---|---|---|
| Rust toolchain | 1.101.0 stable (x86_64-pc-windows-msvc) | Current stable; MSVC target matches installed VS Build Tools |
| Cargo workspace | resolver "2", edition 2021 | Single lockfile for all crates |
| axum | 0.8.9 | Current stable HTTP framework for the web server |
| tokio | 1.55.0 | Async runtime (features: full) |
| sqlx | 0.8.6 | Compile-checked SQL; `mysql` feature for server, `sqlite` for desktop — kept separate per crate |
| serde / serde_json | 1.0.230 / 1.x | Shared response types in `crates/core` |
| thiserror | 2.x | Typed errors, no `unwrap`/`panic` in production paths |
| tracing / tracing-subscriber | 0.1 / 0.3 | Structured logging; env-filter controlled |
| dotenvy | 0.15.7 | `.env` loading for the web server only |

## Desktop

| Component | Version | Why |
|---|---|---|
| tauri | 2.13.1 (+ tauri-build 2.8.1) | Current stable Tauri 2; NSIS bundler, offline WebView2 installer mode |
| @tauri-apps/api | 2.13.0 | Typed `invoke` bridge used by `tauriClient.ts` |
| @tauri-apps/cli | 2.13.1 (devDependency) | `tauri build` / `tauri dev` / icon generation |
| tempfile | 3.x (dev-dep) | SQLite first-run migration tests |

## Frontend

| Component | Version | Why |
|---|---|---|
| React / react-dom | 19.3.1 | Current stable |
| Vite | 7.3.8 | Current stable; `--mode desktop` selects the Tauri API client at build time |
| TypeScript | 5.9.3 | `strict` + solution-style tsconfig project references |
| vitest | 5.1.2 | Unit tests (jsdom + Testing Library); upgraded from 3.x to clear audit advisories |
| jsdom | 29.1.1 | DOM environment for vitest; upgraded from 26.x to clear audit advisories |
| @testing-library/react / jest-dom / user-event | 16.x / 6.x / 14.x | Component tests incl. UI error-state coverage |
| eslint + typescript-eslint + react-hooks | 9.x / 8.x / 7.x | Lint gate (`npm run lint`) |

## Database

| Component | Version | Why |
|---|---|---|
| MySQL (docker image) | `mysql:8.4` (LTS) | Required LTS line; utf8mb4 + InnoDB schema |
| SQLite | via sqlx `libsqlite3-sys` 0.30.1 | Bundled; file created in OS app-data dir on first run |

## Explicit non-choices

- No ORM — sqlx query API only.
- No UI component library — hand-rolled CSS with light/dark custom properties
  (keeps the offline bundle small and dependency-free).
- No calculations, email, subscriptions, licensing or sync — later phases.
- Phase 3: money/area stored as scaled integers (hundredths) end-to-end —
  MySQL `DECIMAL(18,2)`, SQLite `INTEGER` — parsed/validated once in
  `crates/core` (`parse_scaled_decimal`); the API exposes minor units as
  integers so no float ever crosses the boundary.
- No CDN/remote assets anywhere; CSP is set in `tauri.conf.json`.
