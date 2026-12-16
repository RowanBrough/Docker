-- Users who can sign in. role is one of: owner, creator, player.
CREATE TABLE users (
    id            TEXT PRIMARY KEY,
    username      TEXT NOT NULL UNIQUE COLLATE NOCASE,
    password_hash TEXT NOT NULL,
    role          TEXT NOT NULL,
    created_at    TEXT NOT NULL
);

-- Signed-in browser sessions. The token is stored in an HttpOnly cookie.
CREATE TABLE sessions (
    token      TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at TEXT NOT NULL
);

-- One-time invite links created by the owner.
CREATE TABLE invites (
    token      TEXT PRIMARY KEY,
    role       TEXT NOT NULL,
    created_by TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at TEXT NOT NULL,
    used_by    TEXT REFERENCES users(id) ON DELETE SET NULL
);

-- Game servers. state tracks our own setup steps (installing, ready, error);
-- whether the container is running comes live from Docker.
CREATE TABLE servers (
    id               TEXT PRIMARY KEY,
    name             TEXT NOT NULL,
    template_id      TEXT NOT NULL,
    owner_id         TEXT NOT NULL REFERENCES users(id),
    container_name   TEXT NOT NULL UNIQUE,
    port_base        INTEGER NOT NULL,
    port_count       INTEGER NOT NULL,
    settings         TEXT NOT NULL,   -- JSON object of setting key -> value
    console_password TEXT NOT NULL,
    state            TEXT NOT NULL,
    state_message    TEXT NOT NULL DEFAULT '',
    created_at       TEXT NOT NULL
);

-- Players (or other users) added to a server by its creator.
CREATE TABLE server_members (
    server_id TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    user_id   TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (server_id, user_id)
);

CREATE TABLE audit_log (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id   TEXT,
    server_id TEXT,
    action    TEXT NOT NULL,
    detail    TEXT NOT NULL DEFAULT '',
    at        TEXT NOT NULL
);
