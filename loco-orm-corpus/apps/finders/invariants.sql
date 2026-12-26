-- finders invariants. Each query returns zero rows at any quiescent point.

-- @id finders.inv01
-- @dialects postgres,sqlite
-- @desc pages is positive
SELECT "id" FROM "books" WHERE "pages" <= 0;
