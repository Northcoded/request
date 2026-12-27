-- Dates are refreshed by the existing subscription poll, never by opening Home.
ALTER TABLE show_subscriptions ADD COLUMN calendar TEXT NOT NULL DEFAULT '[]';
ALTER TABLE finales ADD COLUMN batch INTEGER NOT NULL DEFAULT 0;
UPDATE app_metadata SET value='30' WHERE key='schema_generation';
-- A partially owned season needs only the missing episodes, never a second pack.
CREATE TABLE season_gaps (
 request INTEGER NOT NULL REFERENCES finales(id) ON DELETE CASCADE,
 episode INTEGER NOT NULL CHECK(episode BETWEEN 1 AND 999),
 next_at INTEGER NOT NULL DEFAULT 0,
 attempts INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY(request,episode)
);
