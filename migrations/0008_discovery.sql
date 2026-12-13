ALTER TABLE acquisition_jobs ADD COLUMN manual_selection INTEGER NOT NULL DEFAULT 0;
UPDATE acquisition_jobs SET manual_selection=1 WHERE listing IS NOT NULL;
CREATE TABLE watches(
 id INTEGER PRIMARY KEY,
 kind TEXT NOT NULL CHECK(kind IN ('author','series','title')),
 term TEXT NOT NULL COLLATE NOCASE,
 next_run INTEGER NOT NULL DEFAULT 0,
 checked INTEGER,
 error TEXT,
 UNIQUE(kind,term)
);
CREATE TABLE discoveries(
 watch_id INTEGER NOT NULL REFERENCES watches(id) ON DELETE CASCADE,
 identity TEXT NOT NULL,
 data TEXT NOT NULL,
 found INTEGER NOT NULL DEFAULT (unixepoch()),
 PRIMARY KEY(watch_id,identity)
);
CREATE INDEX recent_discoveries ON discoveries(found DESC);
CREATE TABLE conversions(job_id INTEGER PRIMARY KEY REFERENCES acquisition_jobs(id),digest TEXT NOT NULL,bytes INTEGER NOT NULL);
UPDATE app_metadata SET value='8' WHERE key='schema_generation';
