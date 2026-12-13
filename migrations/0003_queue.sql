CREATE INDEX request_attempts ON acquisition_jobs(request_id, id DESC);
CREATE INDEX job_history ON acquisition_events(job_id, id DESC);
UPDATE app_metadata SET value='3' WHERE key='schema_generation';
