-- newsroom invariants. Each query returns zero rows at any quiescent point.

-- @id newsroom.inv01
-- @dialects postgres,sqlite
-- @desc articles.revision_no equals the number of revisions
SELECT a."id" FROM "articles" a
WHERE a."revision_no" <> (SELECT COUNT(*) FROM "revisions" r WHERE r."article_id" = a."id");

-- @id newsroom.inv02
-- @dialects postgres,sqlite
-- @desc revision numbers per article are contiguous from 1
SELECT r."article_id" FROM "revisions" r
GROUP BY r."article_id"
HAVING MAX(r."number") <> COUNT(*) OR MIN(r."number") <> 1;

-- @id newsroom.inv03
-- @dialects postgres,sqlite
-- @desc a published article has published_at; a scheduled one has publish_at and no published_at
SELECT "id" FROM "articles"
WHERE ("status" = 'published' AND "published_at" IS NULL)
   OR ("status" = 'scheduled' AND ("publish_at" IS NULL OR "published_at" IS NOT NULL));
