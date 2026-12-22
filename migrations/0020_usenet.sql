-- How to fetch an NZB again later. The link is Prowlarr's own sealed value, not an indexer address.
CREATE TABLE nzb_links (
 id TEXT PRIMARY KEY CHECK(length(id)=40),
 indexer_id INTEGER NOT NULL,
 link TEXT NOT NULL,
 file TEXT NOT NULL,
 title TEXT NOT NULL,
 seen INTEGER NOT NULL DEFAULT (unixepoch())
);
ALTER TABLE movie_choices ADD COLUMN via TEXT NOT NULL DEFAULT 'torrent' CHECK(via IN ('torrent','usenet'));
UPDATE app_metadata SET value='20' WHERE key='schema_generation';
