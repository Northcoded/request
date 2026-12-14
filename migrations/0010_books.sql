ALTER TABLE media_requests ADD COLUMN book_author TEXT;
ALTER TABLE acquisition_jobs ADD COLUMN removed INTEGER NOT NULL DEFAULT 0;
UPDATE app_metadata SET value='10' WHERE key='schema_generation';
ALTER TABLE acquisition_jobs ADD COLUMN managed INTEGER NOT NULL DEFAULT 0;
ALTER TABLE acquisition_jobs ADD COLUMN command TEXT CHECK(command IN ('remove','restart'));
