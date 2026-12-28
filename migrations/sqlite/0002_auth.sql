CREATE TABLE organizations (
    id TEXT NOT NULL PRIMARY KEY,
    name TEXT NOT NULL,
    address TEXT,
    phone TEXT,
    recovery_key_hash TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE users (
    id TEXT NOT NULL PRIMARY KEY,
    organization_id TEXT NOT NULL,
    email TEXT NOT NULL,
    display_name TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (email),
    FOREIGN KEY (organization_id) REFERENCES organizations (id)
);
CREATE INDEX idx_users_org ON users (organization_id);

CREATE TABLE sessions (
    id TEXT NOT NULL PRIMARY KEY,
    user_id TEXT NOT NULL,
    organization_id TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    csrf_token TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    last_activity_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    revoked_at INTEGER,
    FOREIGN KEY (user_id) REFERENCES users (id)
);
CREATE INDEX idx_sessions_user ON sessions (user_id);

CREATE TABLE audit_log (
    id TEXT NOT NULL PRIMARY KEY,
    organization_id TEXT,
    actor_user_id TEXT,
    action TEXT NOT NULL,
    target_user_id TEXT,
    detail TEXT,
    ip_address TEXT,
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_audit_org ON audit_log (organization_id);
CREATE INDEX idx_audit_created ON audit_log (created_at);

UPDATE app_meta SET meta_value = '2' WHERE meta_key = 'schema_version';
