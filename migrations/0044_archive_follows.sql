-- Searches and shelves of the Internet Archive that someone wants to hear about.
CREATE TABLE archive_follows (
    id INTEGER PRIMARY KEY,
    -- What was searched for, or the name of the shelf.
    q TEXT NOT NULL,
    -- The kind of search, or 'shelf'.
    kind TEXT NOT NULL,
    device TEXT,
    due INTEGER NOT NULL DEFAULT 0,
    -- Only what was uploaded from this day on is new.
    since TEXT NOT NULL DEFAULT (date('now')),
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE(q, kind)
);
CREATE TABLE archive_finds (
    id INTEGER PRIMARY KEY,
    follow_id INTEGER NOT NULL REFERENCES archive_follows(id) ON DELETE CASCADE,
    item TEXT NOT NULL,
    -- The card as the Archive page shows it.
    card TEXT NOT NULL,
    at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE(follow_id, item)
);
