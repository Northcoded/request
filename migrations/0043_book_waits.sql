-- Audiobooks to get once they are out, or once someone shares a good copy.
CREATE TABLE book_waits (
    id INTEGER PRIMARY KEY,
    -- Letters and digits of title and author, so one book waits once.
    name TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    author TEXT NOT NULL,
    cover TEXT,
    -- At Audible, when it is known there. Its release date is read again now and then.
    asin TEXT,
    out_on TEXT,
    device TEXT,
    looked INTEGER NOT NULL DEFAULT 0,
    next_at INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
