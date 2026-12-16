-- What a player added to a server may do there (comma-separated).
ALTER TABLE server_members ADD COLUMN perms TEXT NOT NULL DEFAULT 'start,stop,restart,save,logs';

-- Features the owner has switched off for this creator (comma-separated):
-- files, console, edit, delete, backups.
ALTER TABLE users ADD COLUMN disabled_features TEXT NOT NULL DEFAULT '';
-- 1 = can't sign in.
ALTER TABLE users ADD COLUMN suspended INTEGER NOT NULL DEFAULT 0;

-- One-time links the owner makes so someone can choose a new password.
CREATE TABLE password_resets (
    token      TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at TEXT NOT NULL,
    used       INTEGER NOT NULL DEFAULT 0
);

-- Backup schedule. 0 hours = no automatic backups.
INSERT INTO settings (key, value) VALUES
    ('backup_interval_hours', '24'),
    ('backup_keep', '7'),
    ('deleted_keep_days', '14');

CREATE INDEX audit_log_at ON audit_log(at);
