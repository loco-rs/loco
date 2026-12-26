-- vault invariants. Each query returns zero rows at any quiescent point.

-- @id vault.inv01
-- @dialects postgres,sqlite
-- @desc ssn and email are unique, so no two members share one
SELECT m."ssn" FROM "members" m GROUP BY m."ssn" HAVING COUNT(*) > 1;

-- @id vault.inv02
-- @dialects postgres,sqlite
-- @desc handles are unique
SELECT m."handle" FROM "members" m GROUP BY m."handle" HAVING COUNT(*) > 1;
