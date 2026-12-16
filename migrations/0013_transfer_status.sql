ALTER TABLE acquisition_jobs ADD COLUMN client_state TEXT;
ALTER TABLE acquisition_jobs ADD COLUMN seed_count INTEGER;
UPDATE app_metadata SET value='13' WHERE key='schema_generation';
