-- Lists on film blogs, and which sources a household doesn't want.
CREATE TABLE blog_posts (
    url TEXT PRIMARY KEY,
    blog TEXT NOT NULL,
    title TEXT NOT NULL,
    -- The one year the list is about, when it is about one.
    year INTEGER,
    found INTEGER NOT NULL,
    -- Read, or given up on.
    done INTEGER NOT NULL DEFAULT 0,
    tries INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX blog_posts_blog ON blog_posts(blog, found);
CREATE TABLE blog_picks (
    url TEXT NOT NULL REFERENCES blog_posts(url) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    kind TEXT NOT NULL,
    tmdb INTEGER NOT NULL,
    PRIMARY KEY(url,position)
);
CREATE INDEX blog_picks_title ON blog_picks(kind, tmdb);
CREATE TABLE recommendation_off (source TEXT PRIMARY KEY);
