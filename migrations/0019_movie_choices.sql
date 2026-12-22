-- Ranked releases for one movie. Lets a person move to the next one after a bad or failed copy.
CREATE TABLE movie_choices (
 id INTEGER PRIMARY KEY,
 title_key TEXT NOT NULL,
 release_year INTEGER NOT NULL,
 hash TEXT NOT NULL CHECK(length(hash)=40),
 position INTEGER NOT NULL,
 name TEXT NOT NULL,
 source TEXT NOT NULL,
 quality TEXT NOT NULL,
 size INTEGER NOT NULL DEFAULT 0,
 seeders INTEGER,
 matched TEXT NOT NULL,
 checked INTEGER NOT NULL DEFAULT 0,
 remote_id INTEGER,
 -- failed may work later. rejected was a bad copy and is not offered again.
 state TEXT NOT NULL CHECK(state IN ('ready','used','failed','rejected')),
 updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
 UNIQUE(title_key,release_year,hash)
);
UPDATE app_metadata SET value='19' WHERE key='schema_generation';
