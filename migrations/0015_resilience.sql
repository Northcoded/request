-- Waiting on a service is tracked apart from real failures.
ALTER TABLE acquisition_jobs ADD COLUMN waiting_since INTEGER;
ALTER TABLE acquisition_jobs ADD COLUMN waits INTEGER NOT NULL DEFAULT 0;
-- Set once Audiobookshelf confirms that an imported item no longer exists.
ALTER TABLE acquisition_jobs ADD COLUMN gone INTEGER NOT NULL DEFAULT 0;
-- Author matching changed. Null identities are compared from the title and author.
UPDATE media_requests SET book_identity=NULL;
UPDATE app_metadata SET value='15' WHERE key='schema_generation';
