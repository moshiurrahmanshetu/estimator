-- Phase 3: clients, projects, organization currency.
-- Money and area are stored as scaled integers (hundredths) — the SQLite
-- equivalent of MySQL DECIMAL(18,2). No floating point anywhere.

ALTER TABLE organizations ADD COLUMN currency_code TEXT NOT NULL DEFAULT 'BDT';

CREATE TABLE clients (
    id TEXT NOT NULL PRIMARY KEY,
    organization_id TEXT NOT NULL,
    name TEXT NOT NULL,
    company TEXT,
    phone TEXT,
    email TEXT,
    address TEXT,
    notes TEXT,
    is_archived INTEGER NOT NULL DEFAULT 0,
    version INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    FOREIGN KEY (organization_id) REFERENCES organizations (id)
);
CREATE INDEX idx_clients_org ON clients (organization_id);

CREATE TABLE projects (
    id TEXT NOT NULL PRIMARY KEY,
    organization_id TEXT NOT NULL,
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    client_id TEXT,
    location TEXT,
    project_type TEXT NOT NULL,
    building_type TEXT,
    floors INTEGER,
    land_area INTEGER,
    land_unit TEXT,
    construction_area INTEGER,
    construction_unit TEXT,
    start_date TEXT,
    expected_end_date TEXT,
    status TEXT NOT NULL,
    estimated_budget INTEGER,
    notes TEXT,
    is_archived INTEGER NOT NULL DEFAULT 0,
    version INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (organization_id, code),
    FOREIGN KEY (organization_id) REFERENCES organizations (id),
    FOREIGN KEY (client_id) REFERENCES clients (id)
);
CREATE INDEX idx_projects_org ON projects (organization_id);
CREATE INDEX idx_projects_client ON projects (client_id);

UPDATE app_meta SET meta_value = '3' WHERE meta_key = 'schema_version';
