-- What was dictated, only if the user turned that on.
CREATE TABLE dictations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    text TEXT NOT NULL
);

CREATE TABLE scratch_notes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    text TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
