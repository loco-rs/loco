-- readonlyx invariants. Each query returns zero rows at any quiescent point.

-- @id readonlyx.inv01
-- @dialects postgres,sqlite
-- @desc every book has an author
SELECT b."id" FROM "books" b WHERE NOT EXISTS (SELECT 1 FROM "authors" a WHERE a."id" = b."author_id");
