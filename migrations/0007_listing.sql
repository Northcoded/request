ALTER TABLE acquisition_jobs ADD COLUMN listing TEXT;
UPDATE app_metadata SET value='7' WHERE key='schema_generation';
