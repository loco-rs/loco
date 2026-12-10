-- errorsapi invariants. Each query returns zero rows at any quiescent point.

-- @id errorsapi.inv01
-- @dialects postgres,sqlite
-- @desc a member has a handle
SELECT "id" FROM "members" WHERE "handle" IS NULL;
