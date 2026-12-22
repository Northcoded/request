-- What someone has finished in Jellyfin, so Request can offer to clear it out.
CREATE TABLE watched (
 kind TEXT NOT NULL CHECK(kind IN ('movie','season')),
 title_id INTEGER NOT NULL,
 seen_at INTEGER NOT NULL DEFAULT (unixepoch()),
 -- When the offer was made. Empty while the credits may still be rolling.
 offered_at INTEGER,
 -- Someone chose to keep it, so it is not offered again.
 kept INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY(kind,title_id)
);
UPDATE app_metadata SET value='24' WHERE key='schema_generation';
