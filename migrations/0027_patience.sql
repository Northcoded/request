-- wait: TorBox doesn't have this copy yet and has to download it first.
-- trackers: public ones only, one per line, so TorBox finds people who share it.
ALTER TABLE movie_choices ADD COLUMN wait INTEGER NOT NULL DEFAULT 0;
ALTER TABLE movie_choices ADD COLUMN trackers TEXT NOT NULL DEFAULT '';
-- How far TorBox got, and when it last got further. A download that stands still is given up.
ALTER TABLE debrid_transfers ADD COLUMN progress REAL;
ALTER TABLE debrid_transfers ADD COLUMN moved_at INTEGER;
-- Movies wanted as soon as there is a good copy.
CREATE TABLE premieres (
 id INTEGER PRIMARY KEY,
 tmdb INTEGER NOT NULL UNIQUE,
 title TEXT NOT NULL,
 year INTEGER NOT NULL,
 poster TEXT,
 backdrop TEXT,
 device TEXT,
 quality TEXT,
 -- The day it can be watched at home, when TMDB knows one.
 home_on TEXT,
 -- How often the indexers were asked.
 looked INTEGER NOT NULL DEFAULT 0,
 next_at INTEGER NOT NULL DEFAULT 0,
 created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
UPDATE app_metadata SET value='27' WHERE key='schema_generation';
