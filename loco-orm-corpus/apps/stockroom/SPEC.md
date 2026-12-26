# Stockroom corpus app (KPI 17 round, D1116)
Locations (a tree), items (enum kind, decimal price, JSON attrs), stock moves (decimal unit cost, JSON meta).
Steps I01..I10: JSON reads and filters, recursive CTE over the location tree, CTE joined to a table,
window functions (running sum, lag, ntile, first_value), insert_all/upsert_all with returning,
update_all and delete_all with joins, savepoints and rollbacks, enum columns, decimal arithmetic
(grouped `sum(price * qty)`, `avg_decimal`, exact client-side rounding). Written from the guide alone; the Ruby twin is ruby/run.rb.
Named stockroom because apps/inventory already exists (renamed from warehouse, D1155).
