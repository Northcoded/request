-- Cliffhanger serials this house is watching, a chapter every Saturday.
CREATE TABLE serials (
    -- Its name in serials.json.
    id TEXT PRIMARY KEY,
    -- How many of its chapters are open.
    open INTEGER NOT NULL DEFAULT 1,
    -- When the next one opens. Nothing when all of them are.
    due INTEGER,
    -- One bit for each chapter somebody saw.
    seen INTEGER NOT NULL DEFAULT 0,
    -- Every chapter that opens goes to Jellyfin too.
    jellyfin INTEGER NOT NULL DEFAULT 0,
    -- How many went there.
    sent INTEGER NOT NULL DEFAULT 0,
    device TEXT,
    started_at INTEGER NOT NULL DEFAULT (unixepoch())
);
-- What this house decided about single recordings at the Internet Archive.
CREATE TABLE archive_items_judged (
    item TEXT PRIMARY KEY,
    allowed INTEGER NOT NULL,
    at INTEGER NOT NULL DEFAULT (unixepoch())
);
