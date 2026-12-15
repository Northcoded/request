CREATE TABLE household_bookmarks (
    book_key TEXT PRIMARY KEY,
    book TEXT NOT NULL,
    saved_at INTEGER NOT NULL DEFAULT (unixepoch())
);
UPDATE app_metadata SET value='12' WHERE key='schema_generation';
