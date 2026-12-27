-- whereassoc invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Portability: identifiers are double-quoted (ANSI); Postgres and SQLite need nothing special.

-- @id whereassoc.inv01
-- @dialects sqlite,postgres
-- @desc every book has an author
SELECT b."id" FROM "books" b LEFT JOIN "authors" a ON a."id" = b."author_id" WHERE a."id" IS NULL;
