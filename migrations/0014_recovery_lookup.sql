ALTER TABLE acquisition_jobs ADD COLUMN recovery_lookup INTEGER;
UPDATE app_metadata SET value='14' WHERE key='schema_generation';
