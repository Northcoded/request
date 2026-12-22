-- Published TV seasons. Each episode is one .strm file with its own playback token.
CREATE TABLE stream_seasons (
 id INTEGER PRIMARY KEY,
 transfer_id INTEGER NOT NULL REFERENCES debrid_transfers(id),
 tmdb INTEGER NOT NULL,
 season INTEGER NOT NULL,
 title TEXT NOT NULL,
 folder TEXT NOT NULL DEFAULT '',
 state TEXT NOT NULL CHECK(state IN ('preparing','available','repairing','failed','removed')),
 jellyfin_item_id TEXT,
 created_at INTEGER NOT NULL DEFAULT (unixepoch()),
 updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE UNIQUE INDEX stream_seasons_active ON stream_seasons(tmdb,season) WHERE state NOT IN ('removed','failed');
CREATE TABLE stream_episodes (
 id INTEGER PRIMARY KEY,
 season_id INTEGER NOT NULL REFERENCES stream_seasons(id),
 first INTEGER NOT NULL,
 last INTEGER NOT NULL,
 file_id INTEGER NOT NULL,
 -- Only the hash is stored. The token itself is in the .strm file.
 token_hash TEXT UNIQUE,
 file_path TEXT NOT NULL,
 UNIQUE(season_id,first)
);
UPDATE app_metadata SET value='21' WHERE key='schema_generation';
