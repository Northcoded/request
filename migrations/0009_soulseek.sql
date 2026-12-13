-- Only confirmed selections survive a restart. Never store provider credentials.
CREATE TABLE soulseek_selections (
    source_id TEXT PRIMARY KEY,
    manifest TEXT NOT NULL
);
UPDATE app_metadata SET value='9' WHERE key='schema_generation';
ALTER TABLE acquisition_jobs ADD COLUMN peer_position INTEGER;
ALTER TABLE acquisition_jobs ADD COLUMN position_checked INTEGER NOT NULL DEFAULT 0;
