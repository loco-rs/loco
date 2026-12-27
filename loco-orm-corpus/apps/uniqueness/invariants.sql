-- uniqueness invariants. Each query returns zero rows at any quiescent point.

-- @id uniqueness.inv01
-- @dialects postgres,sqlite
-- @desc race_key is unique
SELECT "race_key" FROM "people" WHERE "race_key" IS NOT NULL GROUP BY "race_key" HAVING COUNT(*) > 1;
