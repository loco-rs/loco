-- franchise invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Portability: identifiers are double-quoted (ANSI); Postgres and SQLite need nothing special.

-- @id franchise.inv01
-- @dialects sqlite,postgres
-- @desc every sale belongs to a store of its own franchise
SELECT s."franchise_id", s."id" FROM "sales" s
LEFT JOIN "stores" t ON t."franchise_id" = s."franchise_id" AND t."number" = s."store_number"
WHERE t."number" IS NULL;

-- @id franchise.inv02
-- @dialects sqlite,postgres
-- @desc every sale item belongs to a sale of its own franchise
SELECT i."id" FROM "sale_items" i
LEFT JOIN "sales" s ON s."franchise_id" = i."franchise_id" AND s."id" = i."sale_id"
WHERE s."id" IS NULL;
