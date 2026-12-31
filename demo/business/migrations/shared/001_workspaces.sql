-- Shared by the three work apps. rev counts edits to a workspace, and every
-- record stores the rev that last changed it. epoch changes when the records
-- are replaced by fresh samples.
CREATE TABLE workspaces(
  id INTEGER PRIMARY KEY,
  owner TEXT UNIQUE NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  epoch INTEGER NOT NULL DEFAULT 1,
  seeded INTEGER NOT NULL DEFAULT 0,
  invite TEXT UNIQUE,
  expires INTEGER
) STRICT;
CREATE TABLE members(
  id INTEGER PRIMARY KEY,
  workspace INTEGER NOT NULL REFERENCES workspaces(id),
  account TEXT NOT NULL,
  alias TEXT NOT NULL,
  UNIQUE(workspace, account)
) STRICT;
CREATE INDEX member_account ON members(account, workspace);
-- Earlier builds stored a workspace as one block of text. Keep who belongs
-- where, and let their records start from the samples.
CREATE TABLE IF NOT EXISTS spaces(id INTEGER PRIMARY KEY, owner TEXT);
CREATE TABLE IF NOT EXISTS people(id INTEGER PRIMARY KEY, space INTEGER, account TEXT, alias TEXT);
INSERT INTO workspaces(id, owner) SELECT id, owner FROM spaces;
INSERT INTO members(id, workspace, account, alias) SELECT id, space, account, alias FROM people;
DROP TABLE IF EXISTS versions;
DROP TABLE people;
DROP TABLE spaces;
