-- sqllog invariants. Each query returns zero rows at any quiescent point.

-- @id sqllog.inv01
-- @dialects postgres,sqlite
-- @desc qty is never negative
SELECT "id" FROM "items" WHERE "qty" < 0;
