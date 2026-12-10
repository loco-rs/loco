-- findcreate invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id findcreate.inv01
-- @dialects sqlite,postgres
-- @desc no two users share an email
SELECT "email" FROM "users" GROUP BY "email" HAVING COUNT(*) > 1;

-- @id findcreate.inv02
-- @dialects sqlite,postgres
-- @desc no two tags share a name
SELECT "name" FROM "tags" GROUP BY "name" HAVING COUNT(*) > 1;
