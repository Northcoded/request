-- The household's own video store: one game, kept as it stands. `hour` counts store hours since it opened.
CREATE TABLE video_store (
    id INTEGER PRIMARY KEY CHECK(id=1),
    state TEXT NOT NULL,
    -- When its clock last moved, in real time.
    at INTEGER NOT NULL
);
