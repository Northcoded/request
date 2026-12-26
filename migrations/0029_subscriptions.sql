-- A single episode and a season pack each have their own transfer, choices and playback checks.
-- Zero keeps every existing season's identity, including pending requests and lost copies.
ALTER TABLE stream_seasons ADD COLUMN episode INTEGER NOT NULL DEFAULT 0 CHECK(episode BETWEEN 0 AND 999);
ALTER TABLE stream_seasons ADD COLUMN subject TEXT AS
 ('tv:'||tmdb||':'||season||CASE WHEN episode=0 THEN '' ELSE ':'||episode END);
DROP INDEX stream_seasons_active;
CREATE UNIQUE INDEX stream_seasons_active ON stream_seasons(tmdb,season,episode)
 WHERE state NOT IN ('removed','failed');

-- One household subscription per show. The cursor follows the show into later seasons.
CREATE TABLE show_subscriptions (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 tmdb INTEGER NOT NULL UNIQUE,
 first_season INTEGER NOT NULL,
 season INTEGER NOT NULL,
 name TEXT NOT NULL,
 poster TEXT,
 backdrop TEXT,
 device TEXT,
 quality TEXT,
 next_at INTEGER NOT NULL DEFAULT 0,
 next_on TEXT,
 ended INTEGER NOT NULL DEFAULT 0
);
-- Keep a record after handoff so clearing a watched episode never requests it again.
-- A missing release has its own retry clock and cannot block the following episode.
CREATE TABLE subscription_episodes (
 subscription INTEGER NOT NULL REFERENCES show_subscriptions(id) ON DELETE CASCADE,
 season INTEGER NOT NULL,
 episode INTEGER NOT NULL CHECK(episode BETWEEN 1 AND 999),
 next_at INTEGER DEFAULT 0,
 attempts INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY(subscription,season,episode)
);
CREATE INDEX subscription_due ON subscription_episodes(next_at) WHERE next_at IS NOT NULL;

DROP VIEW titles;
CREATE VIEW titles AS
 SELECT 'movie' AS kind,m.id AS id,coalesce(m.name,replace(m.title,'_ ',': ')) AS name,
  m.release_year AS year,m.tmdb AS tmdb,NULL AS season,NULL AS episode,m.title_key AS shelf,m.release_year AS shelf_year,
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
 SELECT 'season',s.id,coalesce(s.name,replace(s.title,'_ ',': ')),0,s.tmdb,s.season,nullif(s.episode,0),
  s.subject,0,s.subject,s.transfer_id,
  t.fingerprint,t.remote_id,s.jellyfin_item_id,s.device,s.kept,s.state,s.created_at,
  (SELECT c.quality FROM movie_choices c WHERE c.title_key=s.subject
   AND c.release_year=0 AND c.hash=substr(t.fingerprint,4)),
  EXISTS(SELECT 1 FROM lost l WHERE l.kind='season' AND l.title_id=s.id),
  (SELECT l.why FROM lost l WHERE l.kind='season' AND l.title_id=s.id)
 FROM stream_seasons s JOIN debrid_transfers t ON t.id=s.transfer_id
 WHERE s.state NOT IN ('removed','failed');
UPDATE app_metadata SET value='29' WHERE key='schema_generation';
