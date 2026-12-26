-- jsonx2 invariants. Each query returns zero rows at any quiescent point.

-- @id jsonx2.inv01
-- @dialects postgres,sqlite
-- @desc every entry has a writer
SELECT "id" FROM "entries" WHERE "writer_id" NOT IN (SELECT "id" FROM "writers");
