-- Site-wide settings, such as the default limits for creators.
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- Starting defaults: each creator may own 1 server and run 1 at a time.
-- An empty value means "no limit".
INSERT INTO settings (key, value) VALUES ('creator_max_servers', '1'), ('creator_max_running', '1');

-- Per-person overrides. NULL means "use the default".
ALTER TABLE users ADD COLUMN max_servers INTEGER;
ALTER TABLE users ADD COLUMN max_running INTEGER;
