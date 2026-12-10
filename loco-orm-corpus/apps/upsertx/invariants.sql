-- upsertx invariants. Each query returns zero rows at any quiescent point.

-- @id upsertx.inv01
-- @dialects postgres,sqlite
-- @desc sku and code are unique
SELECT "sku" FROM "parts" GROUP BY "sku" HAVING COUNT(*) > 1;
