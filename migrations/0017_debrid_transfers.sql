CREATE TABLE debrid_transfers (
 id INTEGER PRIMARY KEY,
 title TEXT NOT NULL,
 media_type TEXT NOT NULL CHECK(media_type IN ('audiobook','movie','tv')),
 transport TEXT NOT NULL DEFAULT 'torrent' CHECK(transport IN ('torrent','usenet')),
 fingerprint TEXT NOT NULL UNIQUE,
 rights TEXT NOT NULL,
 state TEXT NOT NULL CHECK(state IN ('submitting','uncertain','queued','transferring','ready','failed','deleted')),
 remote_id INTEGER,
 error TEXT,
 created_at INTEGER NOT NULL DEFAULT (unixepoch()),
 updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX debrid_transfers_state ON debrid_transfers(state,updated_at);
UPDATE app_metadata SET value='17' WHERE key='schema_generation';
