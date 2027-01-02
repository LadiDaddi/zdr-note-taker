-- Tagged items, the people behind "Speaker N", and projects. All of it stays in this file.
CREATE TABLE projects (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE people (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    is_me INTEGER NOT NULL DEFAULT 0
);

-- Typed by the user. No voice data is stored.
CREATE TABLE meeting_speakers (
    meeting_id TEXT NOT NULL,
    speaker TEXT NOT NULL,
    person_id INTEGER NOT NULL,
    PRIMARY KEY (meeting_id, speaker)
);

CREATE TABLE items (
    id TEXT PRIMARY KEY,
    meeting_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    -- What the model first chose, so a later fix can be used as an example.
    suggested_kind TEXT,
    text TEXT NOT NULL,
    owner_speaker TEXT,
    owner_person INTEGER,
    due TEXT,
    due_said TEXT,
    line_id TEXT,
    at REAL,
    mentions INTEGER NOT NULL DEFAULT 1,
    important INTEGER NOT NULL DEFAULT 0,
    -- suggested, accepted, dismissed or done
    status TEXT NOT NULL,
    -- Empty means the meeting's own project.
    project_id INTEGER,
    created_at TEXT NOT NULL
);
CREATE INDEX items_by_meeting ON items (meeting_id);
CREATE INDEX items_by_status ON items (status);

-- The user's fixes: a transcript line and what it should have been ('none' = not an item).
CREATE TABLE item_fixes (
    item_id TEXT PRIMARY KEY,
    meeting_id TEXT NOT NULL,
    said TEXT NOT NULL,
    kind TEXT NOT NULL,
    created_at TEXT NOT NULL
);

ALTER TABLE meetings ADD COLUMN project_id INTEGER;
ALTER TABLE meetings ADD COLUMN tagged_at TEXT;

-- Moments the user marked as important while recording, in seconds.
CREATE TABLE meeting_marks (
    meeting_id TEXT NOT NULL,
    at REAL NOT NULL
);
