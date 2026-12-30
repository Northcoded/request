-- Older lists, dug out of a site's archive a page at a time.
ALTER TABLE blog_posts ADD COLUMN kind TEXT;
-- Who made the list. A site that collects other people's lists has many voices.
ALTER TABLE blog_posts ADD COLUMN voice TEXT;
UPDATE blog_posts SET voice=blog;
CREATE INDEX blog_posts_open ON blog_posts(blog, done);
CREATE TABLE blog_indexes (
    url TEXT PRIMARY KEY,
    blog TEXT NOT NULL,
    kind TEXT,
    year INTEGER,
    -- When it was last read. Nothing means not yet.
    read INTEGER
);
