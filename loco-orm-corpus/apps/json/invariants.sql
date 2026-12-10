-- json invariants. Each query returns zero rows at any quiescent point.

-- @id json.inv01
-- @dialects postgres,sqlite
-- @desc every post with an author points at an existing author
SELECT p."id" FROM "posts" p
WHERE p."author_id" IS NOT NULL
  AND NOT EXISTS (SELECT 1 FROM "authors" a WHERE a."id" = p."author_id");

-- @id json.inv02
-- @dialects postgres,sqlite
-- @desc every comment belongs to an existing post
SELECT c."id" FROM "comments" c
WHERE NOT EXISTS (SELECT 1 FROM "posts" p WHERE p."id" = c."post_id");
