-- Devices that asked for notifications. An endpoint is a secret address, so it is never shown or logged.
CREATE TABLE push_devices (
 id TEXT PRIMARY KEY,
 endpoint TEXT NOT NULL UNIQUE,
 p256dh BLOB NOT NULL,
 auth BLOB NOT NULL,
 -- 1: everything in the house. 0: only what this device asked for, and audiobooks.
 everything INTEGER NOT NULL DEFAULT 0,
 unread INTEGER NOT NULL DEFAULT 0,
 updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
-- One signing key for this installation. Replacing it would silently disconnect every device.
CREATE TABLE push_state (
 only INTEGER PRIMARY KEY CHECK(only=1),
 signing_key BLOB NOT NULL,
 last_event INTEGER NOT NULL
);
-- Requests that Request finishes by itself once nobody has the page open.
CREATE TABLE follows (
 id INTEGER PRIMARY KEY,
 kind TEXT NOT NULL CHECK(kind IN ('movie','tv')),
 -- The title and year, or the show and season.
 subject TEXT NOT NULL UNIQUE,
 body TEXT NOT NULL,
 name TEXT NOT NULL,
 device TEXT,
 misses INTEGER NOT NULL DEFAULT 0,
 page_at INTEGER NOT NULL,
 checked_at INTEGER NOT NULL DEFAULT 0,
 created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
UPDATE app_metadata SET value='22' WHERE key='schema_generation';
