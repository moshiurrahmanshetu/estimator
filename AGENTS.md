# AGENTS.md — architecture and quality rules for all phases

## Product shape

Two deployments share UI and Rust business code:

- **Web**: React → Axum → MySQL 8.4 LTS (requires internet for development only).
- **Windows desktop**: React → Tauri 2 → local SQLite. Fully offline, including
  installation. No sync, no network calls.

Domain pipeline (later phases): Measurements → quantities → materials/labour →
rates → BOQ → quotation.

## Repository layout (do not restructure without discussion)

- `crates/core` — pure Rust. **No** database, network, HTTP, or UI dependencies.
  Shared types live here.
- `apps/server` — Axum + Tokio + SQLx, **MySQL feature only**.
- `apps/desktop/src-tauri` — Tauri 2 + SQLx, **SQLite feature only**.
- `frontend/` — one React + TypeScript (strict) + Vite app for both.
- `migrations/mysql/`, `migrations/sqlite/` — separate migration folders, applied
  automatically at startup via `sqlx::migrate!`.

## Frontend rules

- TypeScript `strict`; **no `any`**.
- All UI data access goes through the typed `ApiClient` interface
  (`frontend/src/api/`). Two implementations — HTTP and Tauri invoke — selected
  at build time via the `__API_MODE__` Vite define. **Components must never call
  `fetch` or `invoke` directly.**
- No CDN, remote fonts/images, analytics, or auto-updater (desktop must work
  offline end-to-end).

## Rust rules

- **No `unwrap`/`expect`/`panic` in production paths.** Use typed errors
  (`thiserror`). `unwrap`/`expect` are allowed in `#[cfg(test)]` code only.
- Response/error types are defined once in `crates/core` with serde derives.
  The TypeScript mirror in `frontend/src/api/types.ts` is guarded by
  `types.test.ts` — update both sides together.
- Server must degrade gracefully: database failures return structured error
  responses (e.g. 503), never crash the process.

## Database rules

- Config exclusively via environment variables (`.env` locally; see
  `.env.example`). Never commit secrets or `.env`.
- MySQL schema: utf8mb4 + InnoDB.
- `app_meta(meta_key, meta_value)` stores `schema_version`; read it for status.

## Desktop rules

- SQLite file lives in the OS app-data directory, created on first run.
- Restrictive CSP in `tauri.conf.json`; minimal capabilities
  (`core:default` only, expand deliberately).
- NSIS installer with WebView2 `offlineInstaller`.

## Verification (must pass before considering work done)

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace          # needs MySQL up for the health-success test
cd frontend
npm run typecheck && npm run lint && npm test && npm run build && npm run build:desktop
# apps/desktop/src-tauri: tauri build  (NSIS installer)
```

Never weaken or delete a test to make it pass.

## Process

- One thin vertical slice per phase. Do not build later-phase features
  (projects, measurements, calculations, sync) ahead of schedule.
- Phase 2 (done): auth/orgs/users/roles — Argon2id passwords, hashed
  server-side sessions + CSRF on web; in-memory session + recovery key on
  desktop; permission rules in `crates/core` enforced server- and
  command-side; `organization_id` always comes from the session.
- Phase 3 (done): clients, projects, dashboard — money/area are scaled
  integers (hundredths, `DECIMAL_SCALE`), never floats; MySQL DECIMAL(18,2),
  SQLite INTEGER; org `currency_code` (ISO 4217, default BDT); optimistic
  `version` column rejects stale edits with 409; project `code` unique per
  org; archive/restore only, no hard delete; per-field validation errors
  (`ApiError.fields` / `CommandError.fields`) shown next to inputs.
- Commit lockfiles (`Cargo.lock`, `package-lock.json`).
- Use current stable releases only — no alpha/beta/RC. Record versions in
  `docs/DECISIONS.md`.
