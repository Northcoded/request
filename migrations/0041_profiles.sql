-- Preferences within the same trusted household, not access control.
CREATE TABLE viewers(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE);
INSERT INTO viewers VALUES(1,'Household');
CREATE TABLE opinions(
  viewer INTEGER NOT NULL REFERENCES viewers(id), key TEXT NOT NULL,
  action TEXT NOT NULL CHECK(action IN ('rating','taste','reason')),
  value TEXT NOT NULL, card TEXT NOT NULL, updated INTEGER NOT NULL DEFAULT(unixepoch()),
  PRIMARY KEY(viewer,key,action)
);
CREATE TABLE screenings(
  id INTEGER PRIMARY KEY, viewer INTEGER NOT NULL REFERENCES viewers(id),
  key TEXT NOT NULL, day TEXT NOT NULL, card TEXT NOT NULL
);
CREATE INDEX screenings_month ON screenings(viewer,day);
