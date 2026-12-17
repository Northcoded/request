-- Only a hash of the browser's token is kept.
CREATE TABLE sessions(
  id_hash TEXT PRIMARY KEY,
  client TEXT NOT NULL,
  subject TEXT NOT NULL,
  email TEXT NOT NULL DEFAULT '',
  name TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL DEFAULT (unixepoch()),
  expires_at INTEGER NOT NULL
);
CREATE INDEX sessions_expiry ON sessions(expires_at);
UPDATE app_metadata SET value='16' WHERE key='schema_generation';
