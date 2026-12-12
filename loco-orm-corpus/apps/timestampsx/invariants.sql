-- timestampsx invariants. Each query returns zero rows at any quiescent point.

-- @id timestampsx.inv01
-- @dialects postgres,sqlite
-- @desc a row never has updated_at earlier than created_at
SELECT "id" FROM "entries" WHERE "created_at" IS NOT NULL AND "updated_at" IS NOT NULL AND "updated_at" < "created_at";
