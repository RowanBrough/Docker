-- Friendly names and profile pictures.
ALTER TABLE users ADD COLUMN display_name TEXT;
-- File name inside data/avatars, or NULL for the initials circle.
ALTER TABLE users ADD COLUMN avatar TEXT;

-- The suggestion box: game requests, bug reports and ideas.
CREATE TABLE feedback (
    id          TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind        TEXT NOT NULL,              -- game | bug | idea | other
    title       TEXT NOT NULL,
    body        TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'open', -- open | planned | in_progress | done | declined
    page        TEXT NOT NULL DEFAULT '',   -- where in the dashboard it was sent from
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX feedback_user ON feedback(user_id);

-- Replies on a feedback item, from the owner or the person who sent it.
CREATE TABLE feedback_comments (
    id          TEXT PRIMARY KEY,
    feedback_id TEXT NOT NULL REFERENCES feedback(id) ON DELETE CASCADE,
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    body        TEXT NOT NULL,
    created_at  TEXT NOT NULL
);
CREATE INDEX feedback_comments_item ON feedback_comments(feedback_id);
