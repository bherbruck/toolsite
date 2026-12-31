-- bin is where a product is now. Its moves are in the movements table.
CREATE TABLE products(
  workspace INTEGER NOT NULL REFERENCES workspaces(id),
  sku TEXT NOT NULL CHECK(length(trim(sku)) > 0 AND length(sku) <= 24),
  name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND length(name) <= 60),
  bin TEXT NOT NULL CHECK(length(trim(bin)) > 0 AND length(bin) <= 24),
  reorder_point INTEGER NOT NULL CHECK(reorder_point BETWEEN 0 AND 1000000),
  cost INTEGER NOT NULL CHECK(cost BETWEEN 0 AND 10000000),
  PRIMARY KEY(workspace, sku)
) STRICT, WITHOUT ROWID;
CREATE TABLE purchase_orders(
  workspace INTEGER NOT NULL REFERENCES workspaces(id),
  po TEXT NOT NULL CHECK(length(trim(po)) > 0 AND length(po) <= 24),
  supplier TEXT NOT NULL CHECK(length(trim(supplier)) > 0 AND length(supplier) <= 60),
  ordered_on TEXT NOT NULL,
  due TEXT NOT NULL CHECK(date(due) IS due AND due <= '2100-12-31'),
  PRIMARY KEY(workspace, po),
  CHECK(due >= ordered_on)
) STRICT, WITHOUT ROWID;
CREATE TABLE order_lines(
  workspace INTEGER NOT NULL,
  po TEXT NOT NULL,
  sku TEXT NOT NULL,
  ordered INTEGER NOT NULL CHECK(ordered BETWEEN 1 AND 1000000),
  PRIMARY KEY(workspace, po, sku),
  FOREIGN KEY(workspace, po) REFERENCES purchase_orders(workspace, po),
  FOREIGN KEY(workspace, sku) REFERENCES products(workspace, sku)
) STRICT, WITHOUT ROWID;
-- Stock on hand is the sum of qty. Rows are added, never edited.
CREATE TABLE movements(
  seq INTEGER PRIMARY KEY,
  workspace INTEGER NOT NULL,
  id TEXT NOT NULL CHECK(length(id) BETWEEN 1 AND 48),
  date TEXT NOT NULL CHECK(date(date) IS date AND date BETWEEN '2000-01-01' AND '2100-12-31'),
  sku TEXT NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('opening', 'adjust', 'move', 'count', 'order', 'receipt', 'cancel')),
  qty INTEGER NOT NULL CHECK(qty BETWEEN -1000000 AND 1000000),
  memo TEXT CHECK(length(trim(memo)) > 0 AND length(memo) <= 80),
  bin TEXT CHECK(length(trim(bin)) > 0 AND length(bin) <= 24),
  counted INTEGER,
  po TEXT,
  rev INTEGER NOT NULL,
  UNIQUE(workspace, id),
  FOREIGN KEY(workspace, sku) REFERENCES products(workspace, sku),
  FOREIGN KEY(workspace, po, sku) REFERENCES order_lines(workspace, po, sku),
  CHECK(kind = 'opening' OR memo IS NOT NULL),
  CHECK((kind IN ('order', 'receipt', 'cancel')) = (po IS NOT NULL)),
  CHECK((kind IN ('opening', 'move')) = (bin IS NOT NULL)),
  CHECK((kind = 'count') = (counted IS NOT NULL)),
  CHECK(CASE kind
    WHEN 'opening' THEN qty >= 0
    WHEN 'adjust' THEN qty <> 0
    WHEN 'receipt' THEN qty > 0
    WHEN 'count' THEN 1
    ELSE qty = 0 END)
) STRICT;
CREATE INDEX movement_rev ON movements(workspace, rev);
CREATE INDEX movement_sku ON movements(workspace, sku, seq);
CREATE INDEX movement_po ON movements(workspace, po, sku) WHERE po IS NOT NULL;
