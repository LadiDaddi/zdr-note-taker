-- A meeting on hold cannot be deleted, by hand or by age.
ALTER TABLE meetings ADD COLUMN on_hold INTEGER NOT NULL DEFAULT 0;
-- 'recording' or 'import'.
ALTER TABLE meetings ADD COLUMN source TEXT;

-- Did the user change what the model wrote, and which model was it?
ALTER TABLE items ADD COLUMN edited INTEGER NOT NULL DEFAULT 0;
ALTER TABLE items ADD COLUMN model TEXT;

-- Every Markdown file the app wrote, so deleting a meeting finds them all.
CREATE TABLE note_files (
    path TEXT PRIMARY KEY,
    meeting_id TEXT NOT NULL
);

-- What happened and when. Never what was said. Each row's hash covers the row before it.
CREATE TABLE audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    event TEXT NOT NULL,
    meeting_id TEXT NOT NULL,
    detail TEXT NOT NULL,
    hash TEXT NOT NULL
);

-- The text of a recording in progress, in case the app or the computer stops.
CREATE TABLE recovery (
    id TEXT PRIMARY KEY,
    data TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE recovery_lines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    recovery_id TEXT NOT NULL,
    data TEXT NOT NULL
);
CREATE INDEX recovery_lines_by_recovery ON recovery_lines (recovery_id);
