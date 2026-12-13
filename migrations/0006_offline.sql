CREATE TABLE offline_backups (
 id INTEGER PRIMARY KEY,
 approval TEXT NOT NULL UNIQUE,
 token TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(16)))),
 title TEXT NOT NULL,
 tracks TEXT NOT NULL,
 bytes INTEGER NOT NULL,
 expires INTEGER,
 checked INTEGER,
 next_check INTEGER NOT NULL DEFAULT 0,
 state TEXT NOT NULL DEFAULT 'pending',
 error TEXT
);
CREATE INDEX offline_deadlines ON offline_backups(expires) WHERE state!='expired';
UPDATE app_metadata SET value='6' WHERE key='schema_generation';
