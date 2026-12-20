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
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
-- Removal must not permanently prevent a legitimate re-request.
CREATE UNIQUE INDEX stream_movies_active_source
    ON stream_movies(transfer_id,file_id)
    WHERE state NOT IN ('removed','failed');
CREATE UNIQUE INDEX stream_movies_active_title
    ON stream_movies(title_key,release_year)
    WHERE state NOT IN ('removed','failed');
CREATE INDEX stream_movies_state ON stream_movies(state,updated_at);
UPDATE app_metadata SET value='18' WHERE key='schema_generation';
