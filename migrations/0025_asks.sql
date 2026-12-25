-- Movies and seasons someone asked for that aren't ready yet, and why the last try stopped.
CREATE TABLE asks (
 id INTEGER PRIMARY KEY,
 -- The same subject as in follows.
 subject TEXT NOT NULL UNIQUE,
 kind TEXT NOT NULL CHECK(kind IN ('movie','tv')),
 body TEXT NOT NULL,
 title TEXT NOT NULL,
 poster TEXT,
 state TEXT NOT NULL CHECK(state IN ('working','failed')),
 message TEXT NOT NULL DEFAULT '',
 -- Between 0 and 1, when the source says.
 progress REAL,
 -- Another copy can be tried.
 other INTEGER NOT NULL DEFAULT 0,
 created_at INTEGER NOT NULL DEFAULT (unixepoch()),
 updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
-- What was already under way keeps its place.
INSERT INTO asks(subject,kind,body,title,state,message)
 SELECT subject,kind,body,name,'working','Still working on it.' FROM follows;
-- The day the last episode is due, as TMDB lists it. Looked up soon after this update, then twice a day.
ALTER TABLE finales ADD COLUMN last_on TEXT;
UPDATE finales SET next_at=0 WHERE ended_at IS NULL;
UPDATE app_metadata SET value='25' WHERE key='schema_generation';
