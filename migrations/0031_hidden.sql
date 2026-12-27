-- Household discovery preferences, independent of requests and saved lists.
CREATE TABLE hidden_titles (
    key TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    hidden_at INTEGER NOT NULL DEFAULT (unixepoch())
);
