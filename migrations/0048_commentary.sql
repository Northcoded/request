-- Commentaries from the Internet Archive that go with a film, and how they line up with it.
CREATE TABLE commentaries (
    tmdb INTEGER NOT NULL,
    item TEXT NOT NULL,
    film TEXT NOT NULL,
    who TEXT NOT NULL,
    -- Seconds into the film at which the commentary starts. Less than nothing when it starts first.
    lag REAL NOT NULL DEFAULT 0,
    -- timed: only lined up. Then copying, listing, ready or failed, on the way to Jellyfin.
    state TEXT NOT NULL DEFAULT 'timed',
    why TEXT,
    path TEXT,
    stamp TEXT,
    device TEXT,
    tries INTEGER NOT NULL DEFAULT 0,
    due INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (tmdb, item)
);
