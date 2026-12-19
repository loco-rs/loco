-- workflow invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Portability: identifiers are double-quoted (ANSI); Postgres and SQLite need nothing special.

-- @id workflow.inv01
-- @dialects sqlite,postgres
-- @desc every task belongs to a project
SELECT t."id" FROM "tasks" t LEFT JOIN "projects" p ON p."id" = t."project_id" WHERE p."id" IS NULL;

-- @id workflow.inv02
-- @dialects sqlite,postgres
-- @desc lock_version never goes below zero
SELECT p."id" FROM "projects" p WHERE p."lock_version" < 0;
