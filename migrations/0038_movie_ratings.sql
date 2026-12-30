-- Household opinion, separate from provider scores, playback and explicit verdicts.
CREATE TABLE movie_ratings (
  tmdb INTEGER PRIMARY KEY CHECK(tmdb > 0),
  halves INTEGER NOT NULL CHECK(halves BETWEEN 1 AND 10),
  title TEXT NOT NULL,
  year INTEGER,
  poster TEXT,
  genres TEXT NOT NULL,
  updated INTEGER NOT NULL DEFAULT (unixepoch())
);
