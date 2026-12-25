-- What Request knows about a title it put in Jellyfin, besides where its file is.
-- name: as TMDB writes it. The title column had to be safe for a folder.
-- device: who asked for it, so they hear about trouble with it.
-- kept: someone wants to hold on to it, so it sits in TorBox's AirLock.
ALTER TABLE stream_movies ADD COLUMN tmdb INTEGER;
ALTER TABLE stream_movies ADD COLUMN name TEXT;
ALTER TABLE stream_movies ADD COLUMN device TEXT;
ALTER TABLE stream_movies ADD COLUMN kept INTEGER NOT NULL DEFAULT 0;
ALTER TABLE stream_seasons ADD COLUMN name TEXT;
ALTER TABLE stream_seasons ADD COLUMN device TEXT;
ALTER TABLE stream_seasons ADD COLUMN kept INTEGER NOT NULL DEFAULT 0;
-- Titles whose file TorBox has let go of.
CREATE TABLE lost (
 kind TEXT NOT NULL CHECK(kind IN ('movie','season')),
 title_id INTEGER NOT NULL,
 -- The same subject as in follows and asks.
 subject TEXT NOT NULL,
 seen_at INTEGER NOT NULL DEFAULT (unixepoch()),
 -- 1: someone pressed play. 2: someone asked for it on their phone. Both go first.
 wanted INTEGER NOT NULL DEFAULT 0,
 -- The phone it was asked for on.
 device TEXT,
 -- When another copy was last looked for.
 tried_at INTEGER,
 -- Why Request won't replace it by itself. Empty while it still may.
 why TEXT,
 PRIMARY KEY(kind,title_id)
);
-- Titles Request already replaced once without being asked.
CREATE TABLE returned (
 subject TEXT PRIMARY KEY,
 at INTEGER NOT NULL DEFAULT (unixepoch())
);
-- Set while Request brings back such a title: who hears when it is there.
ALTER TABLE follows ADD COLUMN back TEXT CHECK(back IN ('all','asker','nobody'));
-- The picture quality wanted for a season that is still on the air.
ALTER TABLE finales ADD COLUMN quality TEXT;
-- Everything Request has in Jellyfin right now, movies and seasons alike. A title from before names
-- were kept shows its folder's name, where ": " had to become "_ ".
CREATE VIEW titles AS
 SELECT 'movie' AS kind,m.id AS id,coalesce(m.name,replace(m.title,'_ ',': ')) AS name,
  m.release_year AS year,m.tmdb AS tmdb,NULL AS season,m.title_key AS shelf,m.release_year AS shelf_year,
  'movie:'||m.title_key||':'||m.release_year AS subject,m.transfer_id AS transfer,
  t.fingerprint AS fingerprint,t.remote_id AS remote,m.jellyfin_item_id AS item,m.device AS device,
  m.kept AS kept,m.state AS state,m.created_at AS at,
  (SELECT c.quality FROM movie_choices c WHERE c.title_key=m.title_key AND c.release_year=m.release_year
   AND c.hash=substr(t.fingerprint,4)) AS quality,
  EXISTS(SELECT 1 FROM lost l WHERE l.kind='movie' AND l.title_id=m.id) AS lost,
  (SELECT l.why FROM lost l WHERE l.kind='movie' AND l.title_id=m.id) AS why
 FROM stream_movies m JOIN debrid_transfers t ON t.id=m.transfer_id
 WHERE m.state NOT IN ('removed','failed')
 UNION ALL
 SELECT 'season',s.id,coalesce(s.name,replace(s.title,'_ ',': ')),0,s.tmdb,s.season,
  'tv:'||s.tmdb||':'||s.season,0,'tv:'||s.tmdb||':'||s.season,s.transfer_id,
  t.fingerprint,t.remote_id,s.jellyfin_item_id,s.device,s.kept,s.state,s.created_at,
  (SELECT c.quality FROM movie_choices c WHERE c.title_key='tv:'||s.tmdb||':'||s.season
   AND c.release_year=0 AND c.hash=substr(t.fingerprint,4)),
  EXISTS(SELECT 1 FROM lost l WHERE l.kind='season' AND l.title_id=s.id),
  (SELECT l.why FROM lost l WHERE l.kind='season' AND l.title_id=s.id)
 FROM stream_seasons s JOIN debrid_transfers t ON t.id=s.transfer_id
 WHERE s.state NOT IN ('removed','failed');
UPDATE app_metadata SET value='26' WHERE key='schema_generation';
