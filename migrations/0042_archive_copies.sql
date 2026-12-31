-- Saves from the Internet Archive can be episodes, and can be copied here rather than streamed.
ALTER TABLE archive_saves ADD COLUMN season INTEGER;
ALTER TABLE archive_saves ADD COLUMN number INTEGER;
-- 1 when the video itself is copied. Its path stays empty until the whole file is here and checked.
ALTER TABLE archive_saves ADD COLUMN copy INTEGER NOT NULL DEFAULT 0;
ALTER TABLE archive_saves ADD COLUMN bytes INTEGER;
ALTER TABLE archive_saves ADD COLUMN done INTEGER NOT NULL DEFAULT 0;
ALTER TABLE archive_saves ADD COLUMN sha1 TEXT;
-- Size and time of the copied file, so one that changed since is never deleted.
ALTER TABLE archive_saves ADD COLUMN stamp TEXT;
ALTER TABLE archive_saves ADD COLUMN state TEXT NOT NULL DEFAULT 'ready' CHECK(state IN ('ready','copying','failed'));
ALTER TABLE archive_saves ADD COLUMN why TEXT;
ALTER TABLE archive_saves ADD COLUMN tries INTEGER NOT NULL DEFAULT 0;
-- When to try the copy again, or to check that a streamed one is still at the Archive.
ALTER TABLE archive_saves ADD COLUMN due INTEGER NOT NULL DEFAULT 0;
