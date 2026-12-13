ALTER TABLE acquisition_jobs ADD COLUMN fallback_from INTEGER REFERENCES acquisition_jobs(id);
CREATE UNIQUE INDEX one_fallback ON acquisition_jobs(fallback_from) WHERE fallback_from IS NOT NULL;
UPDATE app_metadata SET value='5' WHERE key='schema_generation';
