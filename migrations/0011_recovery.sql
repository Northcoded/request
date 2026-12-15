ALTER TABLE acquisition_jobs ADD COLUMN one_click INTEGER NOT NULL DEFAULT 0;
ALTER TABLE acquisition_jobs ADD COLUMN paused INTEGER NOT NULL DEFAULT 0;
ALTER TABLE acquisition_jobs ADD COLUMN transport TEXT CHECK(transport IN ('pause','resume'));
ALTER TABLE acquisition_jobs ADD COLUMN progress_at INTEGER;
UPDATE acquisition_jobs SET progress_at=unixepoch() WHERE state='transferring';
CREATE TRIGGER acquisition_progress AFTER UPDATE OF bytes_done,state,paused ON acquisition_jobs
WHEN NEW.state='transferring' AND (OLD.state!='transferring' OR NEW.bytes_done>COALESCE(OLD.bytes_done,0) OR OLD.paused!=NEW.paused)
BEGIN
 UPDATE acquisition_jobs SET progress_at=unixepoch() WHERE id=NEW.id;
END;
CREATE TABLE book_alternatives (
 job_id INTEGER NOT NULL REFERENCES acquisition_jobs(id) ON DELETE CASCADE,
 priority INTEGER NOT NULL,
 source_id TEXT NOT NULL,
 listing TEXT,
 transfer_key TEXT NOT NULL,
 PRIMARY KEY(job_id,priority), UNIQUE(job_id,source_id)
);
ALTER TABLE acquisition_jobs ADD COLUMN transfer_key TEXT;
ALTER TABLE media_requests ADD COLUMN book_identity TEXT;
CREATE INDEX book_identity_idx ON media_requests(book_identity);
UPDATE app_metadata SET value='11' WHERE key='schema_generation';
