-- What the household saved from the Internet Archive. Each is one small .strm file that names a file at archive.org.
CREATE TABLE archive_saves (
    id INTEGER PRIMARY KEY,
    item TEXT NOT NULL,
    file TEXT NOT NULL,
    title TEXT NOT NULL,
    year INTEGER,
    tmdb INTEGER,
    -- The exact address inside the .strm file, so nothing else is ever removed.
    url TEXT NOT NULL,
    path TEXT,
    at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE(item, file)
);
