# Estimator

Civil engineering estimation and construction management product.

- **Web**: React + TypeScript → Axum (Rust) → MySQL 8.4
- **Windows desktop**: React + TypeScript → Tauri 2 → local SQLite (fully offline)

Phase 1 delivers the app shell and a single end-to-end "System Status" slice.
See `AGENTS.md` for architecture rules and `docs/DECISIONS.md` for versions.

## Prerequisites (Windows)

- Rust stable (`rustup default stable`) — provides `cargo`
- Node.js 24 LTS + npm
- Visual Studio Build Tools (MSVC) + Windows SDK — already required by Rust MSVC target
- WebView2 Runtime (preinstalled on Windows 11)
- Docker Desktop **or** a local MySQL 8.4 — only needed for the web backend
- Git

## Repository layout

```
Cargo.toml               # Cargo workspace
crates/core/             # estimator-core: pure Rust types, no I/O
apps/server/             # Axum + SQLx (MySQL) web server
apps/desktop/src-tauri/  # Tauri 2 + SQLx (SQLite) desktop app
frontend/                # React + TS (strict) + Vite, shared by both
migrations/mysql/        # MySQL migrations (sqlx migrate)
migrations/sqlite/       # SQLite migrations (sqlx migrate)
docker-compose.yml       # MySQL 8.4 for local web development
```

## Setup

```powershell
# 1. Rust deps (first build takes a while)
cargo fetch

# 2. Frontend deps
cd frontend
npm install
cd ..

# 3. Environment (web server only)
copy .env.example .env
```

`.env.example` defaults to the docker-compose MySQL on `127.0.0.1:3307`.
Never commit `.env` or real credentials.

## Database

### Option A — Docker (recommended)

```powershell
docker compose up -d        # MySQL 8.4 on port 3307
```

### Option B — Local MySQL 8.4

1. Install MySQL 8.4 LTS (https://dev.mysql.com/downloads/installer/), "Server only".
2. Create the database and user:

   ```sql
   CREATE DATABASE estimator CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
   CREATE USER 'estimator'@'127.0.0.1' IDENTIFIED BY 'estimator';
   GRANT ALL PRIVILEGES ON estimator.* TO 'estimator'@'127.0.0.1';
   FLUSH PRIVILEGES;
   ```

3. Point `DATABASE_URL` in `.env` at it, e.g.
   `mysql://estimator:estimator@127.0.0.1:3306/estimator`.

Migrations in `migrations/mysql/` are applied automatically at server startup.

The desktop app needs no database setup: it creates `estimator.db` inside the
OS app-data directory (`%APPDATA%\com.estimator.desktop\`) on first run and
applies `migrations/sqlite/` automatically.

## Run

### Web (two terminals)

```powershell
# Terminal 1 — API server (applies migrations, listens on 127.0.0.1:8080)
cargo run -p estimator-server

# Terminal 2 — Vite dev server (proxies /api -> 127.0.0.1:8080)
cd frontend
npm run dev        # http://localhost:5173
```

### Desktop (dev)

```powershell
cd apps/desktop/src-tauri
..\..\..\frontend\node_modules\.bin\tauri dev
```

## Test

```powershell
# Rust: fmt check, clippy (warnings are errors), unit + integration tests.
# NOTE: the MySQL "health success" test needs the database running
# (docker compose up -d) or DATABASE_URL pointing at a live MySQL.
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Frontend: type check, lint, unit tests
cd frontend
npm run typecheck
npm run lint
npm test
```

## Build

```powershell
# Web production build -> frontend/dist
cd frontend
npm run build

# Desktop production build + NSIS installer
cd ..\apps\desktop\src-tauri
..\..\..\frontend\node_modules\.bin\tauri build
# Installer: apps/desktop/src-tauri/target/release/bundle/nsis/*.exe
```

The desktop bundle uses WebView2 `offlineInstaller` mode and ships a
restrictive CSP — no CDN, fonts, analytics, or auto-updater.

## Verify the failure path

With the web app running, stop MySQL (`docker compose stop mysql`) and reload
System Status: the UI shows the error state with a Retry button; the API
returns HTTP 503 with `{ "error": "database_unavailable", "message": "..." }`.
The server keeps running.
