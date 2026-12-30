ALTER TABLE impressions ADD COLUMN visits INTEGER NOT NULL DEFAULT 1;
-- No user identifiers, playback positions, or provider tokens.
CREATE TABLE film_history(tmdb INTEGER PRIMARY KEY, played INTEGER NOT NULL DEFAULT (unixepoch()));
CREATE TABLE deep_progress(
    id INTEGER PRIMARY KEY CHECK(id=1),
    cursor INTEGER NOT NULL DEFAULT 0,
    opened INTEGER NOT NULL DEFAULT 0,
    fetched INTEGER NOT NULL DEFAULT 0,
    synced INTEGER NOT NULL DEFAULT 0
);
INSERT INTO deep_progress(id) VALUES(1);
