-- catalog invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Portability: identifiers are double-quoted (ANSI); Postgres and SQLite need nothing special.

-- @id catalog.inv01
-- @dialects sqlite,postgres
-- @desc a department's products_count is the number of its products
SELECT d."id" FROM "departments" d
WHERE d."products_count" <> (SELECT COUNT(*) FROM "products" p WHERE p."department_id" = d."id");

-- @id catalog.inv02
-- @dialects sqlite,postgres
-- @desc a product's reviews_count is the number of reviews that point at it
SELECT p."id" FROM "products" p
WHERE p."reviews_count" <> (SELECT COUNT(*) FROM "reviews" r WHERE r."reviewable_type" = 'Product' AND r."reviewable_id" = p."id");
