-- Seasons still on the air that someone wants once they are finished.
CREATE TABLE finales (
 id INTEGER PRIMARY KEY,
 tmdb INTEGER NOT NULL,
 season INTEGER NOT NULL,
 name TEXT NOT NULL,
 poster TEXT,
 backdrop TEXT,
 device TEXT,
 -- When the last episode was first seen to be out. A full season can take days to appear after that.
 ended_at INTEGER,
 next_at INTEGER NOT NULL DEFAULT 0,
 created_at INTEGER NOT NULL DEFAULT (unixepoch()),
 UNIQUE(tmdb,season)
);
UPDATE app_metadata SET value='23' WHERE key='schema_generation';
