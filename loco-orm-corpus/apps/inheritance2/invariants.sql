-- inheritance2 invariants. Each query returns zero rows at any quiescent point.

-- @id inheritance2.inv01
-- @dialects postgres,sqlite
-- @desc a staff row's type is NULL or one of the known class names
SELECT "id" FROM "staff" WHERE "type" IS NOT NULL AND "type" NOT IN ('Admin::Boss', 'Admin::Director', 'Worker');
