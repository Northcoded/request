-- Lists that recommend titles, and what the household thinks of them.
CREATE TABLE recommendation_sources (
    id TEXT PRIMARY KEY,
    checked INTEGER NOT NULL,
    -- The last time it answered in full.
    fresh INTEGER,
    note TEXT,
    problem TEXT
);
CREATE TABLE recommendation_picks (
    source TEXT NOT NULL REFERENCES recommendation_sources(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    kind TEXT NOT NULL,
    tmdb INTEGER NOT NULL,
    PRIMARY KEY(source,position)
);
CREATE TABLE recommendation_cards (
    kind TEXT NOT NULL,
    tmdb INTEGER NOT NULL,
    card TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY(kind,tmdb)
);
-- A list that only has names is matched once. An empty match is tried again later.
CREATE TABLE recommendation_matches (
    name TEXT PRIMARY KEY,
    tmdb INTEGER,
    at INTEGER NOT NULL
);
-- "More like this" and "Seen it". "Not for me" is the hidden list.
CREATE TABLE taste (
    key TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    verdict TEXT NOT NULL CHECK(verdict IN ('more','seen')),
    at INTEGER NOT NULL DEFAULT (unixepoch())
);
