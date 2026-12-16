-- Who brought each person in, so creators can look after the people they
-- invited. Filled in from the invites that were already used.
ALTER TABLE users ADD COLUMN invited_by TEXT REFERENCES users(id) ON DELETE SET NULL;
UPDATE users SET invited_by = (SELECT i.created_by FROM invites i WHERE i.used_by = users.id LIMIT 1);
