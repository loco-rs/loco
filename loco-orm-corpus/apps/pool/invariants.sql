-- pool invariants. Each query returns zero rows at any quiescent point.

-- @id pool.inv01
-- @dialects postgres,sqlite
-- @desc the single seeded row is still there
SELECT 1 WHERE (SELECT COUNT(*) FROM "things") <> 1;
