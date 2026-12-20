-- One-movie STRM experiment. A token authorizes only one remote file.
-- Never store the raw playback token; it is held solely in its .strm file.
CREATE TABLE stream_movies (
    id INTEGER PRIMARY KEY,
    transfer_id INTEGER NOT NULL REFERENCES debrid_transfers(id),
    file_id INTEGER NOT NULL,
    title TEXT NOT NULL,
    title_key TEXT NOT NULL,
    release_year INTEGER NOT NULL,
    token_hash TEXT UNIQUE,
    file_path TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL CHECK(state IN ('preparing','available','repairing','failed','removed')),
    jellyfin_item_id TEXT,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE(transfer_id,file_id),
    UNIQUE(title_key,release_year)
);
CREATE INDEX stream_movies_state ON stream_movies(state,updated_at);
UPDATE app_metadata SET value='18' WHERE key='schema_generation';
