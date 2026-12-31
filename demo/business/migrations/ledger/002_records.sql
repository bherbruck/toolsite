CREATE TABLE accounts(id INTEGER PRIMARY KEY, name TEXT NOT NULL) STRICT;
INSERT INTO accounts(id, name) VALUES
  (0, 'Cash'), (1, 'Receivables'), (2, 'Equipment'), (3, 'Payables'),
  (4, 'Equity'), (5, 'Sales'), (6, 'Supplies'), (7, 'Rent'),
  (8, 'Payroll'), (9, 'Software'), (10, 'Marketing'), (11, 'Utilities');
-- The journal only grows. A mistake is corrected by an entry that reverses it.
CREATE TABLE entries(
  seq INTEGER PRIMARY KEY,
  workspace INTEGER NOT NULL REFERENCES workspaces(id),
  id TEXT NOT NULL CHECK(length(id) BETWEEN 1 AND 48),
  date TEXT NOT NULL CHECK(date(date) IS date AND date BETWEEN '2000-01-01' AND '2100-12-31'),
  memo TEXT NOT NULL CHECK(length(trim(memo)) > 0 AND length(memo) <= 90),
  debit INTEGER NOT NULL REFERENCES accounts(id),
  credit INTEGER NOT NULL REFERENCES accounts(id),
  amount INTEGER NOT NULL CHECK(amount BETWEEN 1 AND 1000000000),
  reverses TEXT,
  pays TEXT,
  rev INTEGER NOT NULL,
  UNIQUE(workspace, id),
  UNIQUE(workspace, reverses),
  FOREIGN KEY(workspace, reverses) REFERENCES entries(workspace, id),
  FOREIGN KEY(workspace, pays) REFERENCES entries(workspace, id),
  CHECK(debit <> credit),
  CHECK(reverses IS NULL OR pays IS NULL),
  CHECK(pays IS NULL OR (debit = 0 AND credit = 1))
) STRICT;
CREATE INDEX entry_rev ON entries(workspace, rev);
CREATE INDEX entry_pays ON entries(workspace, pays) WHERE pays IS NOT NULL;
CREATE TABLE invoices(
  workspace INTEGER NOT NULL,
  entry TEXT NOT NULL,
  number INTEGER NOT NULL CHECK(number BETWEEN 1 AND 999999),
  customer TEXT NOT NULL CHECK(length(trim(customer)) > 0 AND length(customer) <= 80),
  seller TEXT NOT NULL CHECK(length(trim(seller)) > 0 AND length(seller) <= 80),
  due TEXT NOT NULL CHECK(date(due) IS due AND due <= '2100-12-31'),
  PRIMARY KEY(workspace, entry),
  UNIQUE(workspace, number),
  FOREIGN KEY(workspace, entry) REFERENCES entries(workspace, id)
) STRICT, WITHOUT ROWID;
CREATE TABLE invoice_lines(
  workspace INTEGER NOT NULL,
  entry TEXT NOT NULL,
  position INTEGER NOT NULL CHECK(position BETWEEN 0 AND 19),
  name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND length(name) <= 80),
  quantity INTEGER NOT NULL CHECK(quantity BETWEEN 1 AND 100000),
  price INTEGER NOT NULL CHECK(price BETWEEN 1 AND 1000000000),
  PRIMARY KEY(workspace, entry, position),
  FOREIGN KEY(workspace, entry) REFERENCES invoices(workspace, entry)
) STRICT, WITHOUT ROWID;
CREATE TABLE statements(
  workspace INTEGER NOT NULL REFERENCES workspaces(id),
  date TEXT NOT NULL CHECK(date(date) IS date AND date BETWEEN '2000-01-01' AND '2100-12-31'),
  balance INTEGER NOT NULL,
  rev INTEGER NOT NULL,
  PRIMARY KEY(workspace, date)
) STRICT, WITHOUT ROWID;
-- The key lets each cash entry clear the bank once.
CREATE TABLE statement_entries(
  workspace INTEGER NOT NULL,
  entry TEXT NOT NULL,
  statement TEXT NOT NULL,
  PRIMARY KEY(workspace, entry),
  FOREIGN KEY(workspace, entry) REFERENCES entries(workspace, id),
  FOREIGN KEY(workspace, statement) REFERENCES statements(workspace, date)
) STRICT, WITHOUT ROWID;
CREATE INDEX statement_matches ON statement_entries(workspace, statement);
-- Everything that has happened to each invoice, in posting order.
CREATE VIEW invoice_events AS
  SELECT workspace, entry AS invoice, seq, e.date, e.rev, 0 AS paid, 0 AS void
    FROM invoices JOIN entries e USING(workspace) WHERE e.id = entry
  UNION ALL
  SELECT workspace, pays, seq, date, rev, amount, 0 FROM entries WHERE pays IS NOT NULL
  UNION ALL
  SELECT r.workspace, p.pays, r.seq, r.date, r.rev, -r.amount, 0
    FROM entries r JOIN entries p ON p.workspace = r.workspace AND p.id = r.reverses
    WHERE p.pays IS NOT NULL
  UNION ALL
  SELECT r.workspace, r.reverses, r.seq, r.date, r.rev, 0, 1
    FROM entries r JOIN invoices i ON i.workspace = r.workspace AND i.entry = r.reverses;
