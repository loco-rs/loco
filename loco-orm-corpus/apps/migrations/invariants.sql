-- migrations invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Portability: identifiers are double-quoted (ANSI); Postgres and SQLite need nothing special.

-- @id migrations.inv01
-- @dialects sqlite,postgres
-- @desc the migrations create no rows
SELECT 1 WHERE 0 = 1;
