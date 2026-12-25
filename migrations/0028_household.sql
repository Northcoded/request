-- Movies and shows saved for later. They used to stay in one browser.
CREATE TABLE watchlist (
 key TEXT PRIMARY KEY,
 -- What the card shows, as JSON.
 card TEXT NOT NULL,
 saved_at INTEGER NOT NULL DEFAULT (unixepoch())
);
-- Services that stopped working, and when a phone was told.
CREATE TABLE alarms (
 name TEXT PRIMARY KEY,
 message TEXT NOT NULL,
 since INTEGER NOT NULL DEFAULT (unixepoch()),
 told_at INTEGER
);
UPDATE app_metadata SET value='28' WHERE key='schema_generation';
