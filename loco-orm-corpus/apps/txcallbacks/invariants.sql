-- txcallbacks invariants. Each query returns zero rows at any quiescent point.

-- @id txcallbacks.inv01
-- @dialects postgres,sqlite
-- @desc a title is never empty
SELECT "id" FROM "notes" WHERE "title" = '';
