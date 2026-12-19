-- pluckx invariants. Each query returns zero rows at any quiescent point.

-- @id pluckx.inv01
-- @dialects postgres,sqlite
-- @desc every item has a category
SELECT b."id" FROM "items" b WHERE NOT EXISTS (SELECT 1 FROM "categories" a WHERE a."id" = b."category_id");
