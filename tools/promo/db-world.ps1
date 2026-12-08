# Makes the made-up SQLite database the db plugin shows in the promotional video (tools/promo.ps1,
# the sixth cut): a small shop's customers, products, orders and their lines, and a view of each
# order's total. Every name and number is made up.
#
#   pwsh tools/promo/db-world.ps1 -Out U:\shop.db
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
if (-not (Get-Command sqlite3 -ErrorAction SilentlyContinue)) { throw 'db-world: sqlite3 is not on the PATH' }
Remove-Item -LiteralPath $Out -ErrorAction SilentlyContinue

$sql = @'
CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, city TEXT, joined DATE NOT NULL);
CREATE TABLE products (id INTEGER PRIMARY KEY, name TEXT NOT NULL, price_cents INTEGER NOT NULL, stock INTEGER NOT NULL DEFAULT 0);
CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INTEGER NOT NULL REFERENCES customers(id), placed DATE NOT NULL, status TEXT NOT NULL);
CREATE TABLE order_lines (order_id INTEGER NOT NULL REFERENCES orders(id), product_id INTEGER NOT NULL REFERENCES products(id), count INTEGER NOT NULL, PRIMARY KEY (order_id, product_id));
CREATE INDEX orders_by_customer ON orders(customer_id);
CREATE VIEW order_totals AS
  SELECT o.id AS order_id, c.name AS customer, o.status, SUM(l.count * p.price_cents) / 100.0 AS total
  FROM orders o JOIN customers c ON c.id = o.customer_id JOIN order_lines l ON l.order_id = o.id JOIN products p ON p.id = l.product_id
  GROUP BY o.id;
INSERT INTO customers (name, city, joined) VALUES
  ('Ada Brooks', 'Leeds', '2025-03-02'), ('Ben Okafor', 'Lagos', '2025-04-18'), ('Chen Wei', 'Chengdu', '2025-05-09'),
  ('Dana Silva', 'Porto', '2025-06-21'), ('Emil Novak', 'Brno', '2025-08-30'), ('Fatima Zahra', 'Rabat', '2025-10-11');
INSERT INTO products (name, price_cents, stock) VALUES
  ('Mug', 1200, 140), ('Notebook', 800, 320), ('Hoodie', 4500, 36), ('Sticker pack', 300, 900), ('Desk mat', 2600, 58), ('Water bottle', 1800, 0);
INSERT INTO orders (customer_id, placed, status) VALUES
  (1, '2026-11-02', 'shipped'), (2, '2026-11-05', 'shipped'), (3, '2026-11-17', 'paid'), (1, '2026-11-24', 'paid'),
  (4, '2026-12-01', 'new'), (5, '2026-12-03', 'new'), (6, '2026-12-06', 'cancelled'), (3, '2026-12-08', 'new');
INSERT INTO order_lines (order_id, product_id, count) VALUES
  (1, 1, 2), (1, 4, 3), (2, 3, 1), (3, 2, 4), (3, 5, 1), (4, 6, 2), (5, 1, 1), (5, 3, 1), (6, 4, 10), (7, 5, 1), (8, 2, 2), (8, 1, 1);
'@
$sql | sqlite3 $Out
if ($LASTEXITCODE -ne 0) { throw 'db-world: sqlite3 failed' }
"db-world: $Out ($((sqlite3 $Out 'SELECT COUNT(*) FROM orders')) orders)"
