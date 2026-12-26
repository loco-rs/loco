-- datetimex invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id datetimex.inv01
-- @dialects sqlite,postgres
-- @desc every stamp has a name
SELECT "id" FROM "stamps" WHERE "name" IS NULL OR "name" = '';
