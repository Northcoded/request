-- What this house decided about films at the Internet Archive. Some only join the shelves once allowed.
CREATE TABLE archive_judged (
    tmdb INTEGER PRIMARY KEY,
    allowed INTEGER NOT NULL,
    at INTEGER NOT NULL DEFAULT (unixepoch())
);
