-- attrassign invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id attrassign.inv01
-- @dialects sqlite,postgres
-- @desc no account has a negative score
SELECT "id" FROM "accounts" WHERE "score" < 0;
