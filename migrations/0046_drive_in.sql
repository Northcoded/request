-- Evenings at the drive-in: what runs before a film, as a playlist in Jellyfin.
CREATE TABLE drive_ins (
    id INTEGER PRIMARY KEY,
    tmdb INTEGER NOT NULL UNIQUE,
    title TEXT NOT NULL,
    -- The pieces in order, by their name at the Internet Archive.
    pieces TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'copying' CHECK(state IN ('copying','listing','ready','failed')),
    why TEXT,
    -- Jellyfin's numbers for the playlist and everything on it.
    playlist TEXT,
    items TEXT,
    device TEXT,
    tries INTEGER NOT NULL DEFAULT 0,
    due INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
-- Short films copied for them. Several evenings can share one.
CREATE TABLE drive_in_clips (
    item TEXT PRIMARY KEY,
    path TEXT NOT NULL,
    -- Size and time of the file, so one that changed since is never deleted.
    stamp TEXT NOT NULL
);
