CREATE TABLE media_requests (
 id INTEGER PRIMARY KEY,
 provider TEXT NOT NULL,
 external_id TEXT NOT NULL,
 title TEXT NOT NULL,
 created_at INTEGER NOT NULL DEFAULT (unixepoch()),
 UNIQUE(provider, external_id)
);
CREATE TABLE acquisition_jobs (
 id INTEGER PRIMARY KEY,
 request_id INTEGER NOT NULL REFERENCES media_requests(id),
 state TEXT NOT NULL DEFAULT 'requested' CHECK(state IN ('requested','searching','awaiting_selection','queued','transferring','verifying','importing','completed','failed','cancelled')),
 attempt INTEGER NOT NULL DEFAULT 0 CHECK(attempt >= 0),
 updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
 error TEXT
);
CREATE UNIQUE INDEX acquisition_active_request ON acquisition_jobs(request_id) WHERE state NOT IN ('completed','failed','cancelled');
CREATE TABLE acquisition_events (
 id INTEGER PRIMARY KEY,
 job_id INTEGER NOT NULL REFERENCES acquisition_jobs(id),
 state TEXT NOT NULL,
 created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TRIGGER acquisition_initial_event AFTER INSERT ON acquisition_jobs BEGIN
 INSERT INTO acquisition_events(job_id,state) VALUES (NEW.id,NEW.state);
END;
CREATE TRIGGER acquisition_state_event AFTER UPDATE OF state ON acquisition_jobs WHEN OLD.state <> NEW.state BEGIN
 INSERT INTO acquisition_events(job_id,state) VALUES (NEW.id,NEW.state);
END;
UPDATE app_metadata SET value='2' WHERE key='schema_generation';
