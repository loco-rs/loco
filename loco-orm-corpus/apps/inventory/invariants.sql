-- inventory invariants. Each query returns zero rows at any quiescent point.

-- @id inventory.inv01
-- @dialects postgres,sqlite
-- @desc a level never reserves more than it holds, and never holds a negative quantity
SELECT "warehouse_id", "product_id" FROM "stock_levels"
WHERE "on_hand" < 0 OR "reserved" > "on_hand";

-- @id inventory.inv02
-- @dialects postgres,sqlite
-- @desc a transfer never moves stock inside one warehouse
SELECT "id" FROM "transfers" WHERE "from_wh_id" = "to_wh_id";

-- @id inventory.inv03
-- @dialects postgres,sqlite
-- @desc no ledger row moves zero units
SELECT "id" FROM "stock_moves" WHERE "qty" = 0;
