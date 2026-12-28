-- Phase 3: clients, projects, organization currency.

ALTER TABLE organizations
    ADD COLUMN currency_code CHAR(3) NOT NULL DEFAULT 'BDT' AFTER phone;

CREATE TABLE clients (
    id CHAR(36) NOT NULL PRIMARY KEY,
    organization_id CHAR(36) NOT NULL,
    name VARCHAR(200) NOT NULL,
    company VARCHAR(200) NULL,
    phone VARCHAR(50) NULL,
    email VARCHAR(320) NULL,
    address VARCHAR(500) NULL,
    notes TEXT NULL,
    is_archived TINYINT(1) NOT NULL DEFAULT 0,
    version BIGINT NOT NULL DEFAULT 1,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    KEY idx_clients_org (organization_id),
    CONSTRAINT fk_clients_org FOREIGN KEY (organization_id) REFERENCES organizations (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE projects (
    id CHAR(36) NOT NULL PRIMARY KEY,
    organization_id CHAR(36) NOT NULL,
    code VARCHAR(50) NOT NULL,
    name VARCHAR(200) NOT NULL,
    client_id CHAR(36) NULL,
    location VARCHAR(500) NULL,
    project_type VARCHAR(32) NOT NULL,
    building_type VARCHAR(200) NULL,
    floors INT NULL,
    land_area DECIMAL(18,2) NULL,
    land_unit VARCHAR(8) NULL,
    construction_area DECIMAL(18,2) NULL,
    construction_unit VARCHAR(8) NULL,
    start_date VARCHAR(10) NULL,
    expected_end_date VARCHAR(10) NULL,
    status VARCHAR(32) NOT NULL,
    estimated_budget DECIMAL(18,2) NULL,
    notes TEXT NULL,
    is_archived TINYINT(1) NOT NULL DEFAULT 0,
    version BIGINT NOT NULL DEFAULT 1,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    UNIQUE KEY uq_projects_code (organization_id, code),
    KEY idx_projects_org (organization_id),
    KEY idx_projects_client (client_id),
    CONSTRAINT fk_projects_org FOREIGN KEY (organization_id) REFERENCES organizations (id),
    CONSTRAINT fk_projects_client FOREIGN KEY (client_id) REFERENCES clients (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

UPDATE app_meta SET meta_value = '3' WHERE meta_key = 'schema_version';
