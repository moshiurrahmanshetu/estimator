CREATE TABLE app_meta (
    meta_key TEXT NOT NULL PRIMARY KEY,
    meta_value TEXT NOT NULL
);

INSERT INTO app_meta (meta_key, meta_value) VALUES ('schema_version', '1');
