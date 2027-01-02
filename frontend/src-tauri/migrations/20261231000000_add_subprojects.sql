-- Projects inside projects, to any depth, and items broken down into smaller ones.
-- A name must be unique among its neighbours only, so every sub-item can have its own "Meetings".
CREATE TABLE projects_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL COLLATE NOCASE,
    parent_id INTEGER
);
INSERT INTO projects_new (id, name) SELECT id, name FROM projects;
DROP TABLE projects;
ALTER TABLE projects_new RENAME TO projects;
CREATE UNIQUE INDEX projects_by_place ON projects (COALESCE(parent_id, 0), name);

-- Each project with itself and everything below it.
CREATE VIEW project_branches AS
    WITH RECURSIVE b (root, id) AS (
        SELECT id, id FROM projects
        UNION
        SELECT b.root, p.id FROM projects p JOIN b ON p.parent_id = b.id
    )
    SELECT root, id FROM b;

-- "Project > Sub-item". Names cannot contain ">".
CREATE VIEW project_paths AS
    WITH RECURSIVE t (id, path, depth) AS (
        SELECT id, name, 1 FROM projects WHERE parent_id IS NULL
        UNION ALL
        SELECT p.id, t.path || ' > ' || p.name, t.depth + 1 FROM projects p JOIN t ON p.parent_id = t.id
    )
    SELECT id, path, depth FROM t;

ALTER TABLE items ADD COLUMN parent_id TEXT;
