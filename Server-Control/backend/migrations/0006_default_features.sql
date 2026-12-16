-- Feature switches get a default for all creators, like the limits.
-- features_override = 1 means this person has their own switches;
-- 0 means they follow the default. People who already had something
-- switched off keep it as their own setting.
ALTER TABLE users ADD COLUMN features_override INTEGER NOT NULL DEFAULT 0;
UPDATE users SET features_override = 1 WHERE disabled_features != '';
INSERT OR IGNORE INTO settings (key, value) VALUES ('default_disabled_features', '');
