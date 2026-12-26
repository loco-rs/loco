-- largedata invariants. Each query returns zero rows at any quiescent point.

-- @id largedata.inv01
-- @dialects postgres,sqlite
-- @desc a title is never empty
SELECT "id" FROM "docs" WHERE "title" = '';
