CREATE TABLE projects(
  workspace INTEGER NOT NULL REFERENCES workspaces(id),
  id TEXT NOT NULL CHECK(length(id) BETWEEN 1 AND 48),
  name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND length(name) <= 60),
  position REAL NOT NULL,
  rev INTEGER NOT NULL,
  PRIMARY KEY(workspace, id)
) STRICT, WITHOUT ROWID;
CREATE UNIQUE INDEX project_name ON projects(workspace, name COLLATE NOCASE);
CREATE TABLE project_lanes(
  workspace INTEGER NOT NULL,
  project TEXT NOT NULL,
  position INTEGER NOT NULL CHECK(position BETWEEN 0 AND 3),
  lane INTEGER NOT NULL CHECK(lane BETWEEN 0 AND 3),
  PRIMARY KEY(workspace, project, position),
  UNIQUE(workspace, project, lane),
  FOREIGN KEY(workspace, project) REFERENCES projects(workspace, id)
) STRICT, WITHOUT ROWID;
CREATE TABLE tasks(
  workspace INTEGER NOT NULL,
  id TEXT NOT NULL CHECK(length(id) BETWEEN 1 AND 48),
  project TEXT NOT NULL,
  title TEXT NOT NULL CHECK(length(trim(title)) > 0 AND length(title) <= 100),
  note TEXT NOT NULL CHECK(length(note) <= 500),
  start_date TEXT NOT NULL CHECK(date(start_date) IS start_date AND start_date >= '2000-01-01'),
  end_date TEXT NOT NULL CHECK(date(end_date) IS end_date AND end_date <= '2100-12-31'),
  lane INTEGER NOT NULL CHECK(lane BETWEEN 0 AND 3),
  priority INTEGER NOT NULL CHECK(priority BETWEEN 0 AND 2),
  owner INTEGER,
  hours INTEGER CHECK(hours BETWEEN 1 AND 10000),
  position REAL NOT NULL,
  rev INTEGER NOT NULL,
  deleted INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY(workspace, id),
  FOREIGN KEY(workspace, project) REFERENCES projects(workspace, id),
  CHECK(start_date <= end_date)
) STRICT, WITHOUT ROWID;
CREATE INDEX task_rev ON tasks(workspace, rev);
CREATE TABLE task_checks(
  workspace INTEGER NOT NULL,
  task TEXT NOT NULL,
  position INTEGER NOT NULL,
  label TEXT NOT NULL CHECK(length(trim(label)) > 0 AND length(label) <= 100),
  done INTEGER NOT NULL CHECK(done IN (0, 1)),
  PRIMARY KEY(workspace, task, position),
  FOREIGN KEY(workspace, task) REFERENCES tasks(workspace, id)
) STRICT, WITHOUT ROWID;
CREATE TABLE task_dependencies(
  workspace INTEGER NOT NULL,
  task TEXT NOT NULL,
  needs TEXT NOT NULL,
  PRIMARY KEY(workspace, task, needs),
  FOREIGN KEY(workspace, task) REFERENCES tasks(workspace, id),
  FOREIGN KEY(workspace, needs) REFERENCES tasks(workspace, id)
) STRICT, WITHOUT ROWID;
CREATE INDEX task_followers ON task_dependencies(workspace, needs);
