CREATE TABLE impressions (
    key TEXT PRIMARY KEY,
    seen INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX impressions_recent ON impressions(seen);

-- A long season or frequent seeking should count as one release.
CREATE TABLE playback_samples (
    transfer INTEGER NOT NULL REFERENCES debrid_transfers(id) ON DELETE CASCADE,
    file INTEGER NOT NULL,
    source TEXT NOT NULL,
    worked INTEGER NOT NULL,
    checked INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY(transfer,file)
);
CREATE INDEX playback_recent ON playback_samples(checked);
CREATE INDEX choice_hash ON movie_choices(hash);
CREATE TABLE first_uhd (
    kind TEXT NOT NULL,
    tmdb INTEGER NOT NULL,
    available INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY(kind,tmdb)
);

-- An upgrade must not make a household's existing 4K library look brand new.
INSERT INTO first_uhd(kind,tmdb,available)
SELECT kind,tmdb,min(at) FROM titles WHERE state='available' AND item IS NOT NULL
AND NOT lost AND quality='2160p' AND tmdb IS NOT NULL GROUP BY kind,tmdb;
