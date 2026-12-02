-- cms invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id cms.inv01
-- @dialects postgres,sqlite
-- @desc path, depth and site follow from the parent
SELECT c.id
FROM pages c
LEFT JOIN pages p ON p.id = c.parent_id
WHERE (c.parent_id IS NULL AND (c.path <> '/' || c.slug OR c.depth <> 0))
   OR (c.parent_id IS NOT NULL AND (c.path <> p.path || '/' || c.slug
                                    OR c.depth <> p.depth + 1
                                    OR c.site_id <> p.site_id));

-- @id cms.inv01
-- @dialects mysql
-- @desc path, depth and site follow from the parent
SELECT c.id
FROM pages c
LEFT JOIN pages p ON p.id = c.parent_id
WHERE (c.parent_id IS NULL AND (c.path <> CONCAT('/', c.slug) OR c.depth <> 0))
   OR (c.parent_id IS NOT NULL AND (c.path <> CONCAT(p.path, '/', c.slug)
                                    OR c.depth <> p.depth + 1
                                    OR c.site_id <> p.site_id));

-- @id cms.inv02
-- @dialects all
-- @desc the parent chain of every page reaches a root within 900 steps (MySQL cte_max_recursion_depth defaults to 1000)
WITH RECURSIVE chain (start_id, cur_id, steps) AS (
  SELECT id, parent_id, 1 FROM pages WHERE parent_id IS NOT NULL
  UNION ALL
  SELECT ch.start_id, p.parent_id, ch.steps + 1
  FROM chain ch JOIN pages p ON p.id = ch.cur_id
  WHERE p.parent_id IS NOT NULL AND ch.steps < 901
)
SELECT start_id FROM chain WHERE steps > 900 OR cur_id = start_id;

-- @id cms.inv03
-- @dialects all
-- @desc scheduled <=> publish_at set; published => published_at set (pages and posts)
SELECT 'page' AS kind, id FROM pages
WHERE (status = 'scheduled' AND publish_at IS NULL)
   OR (status <> 'scheduled' AND publish_at IS NOT NULL)
   OR (status = 'published' AND published_at IS NULL)
UNION ALL
SELECT 'post' AS kind, id FROM posts
WHERE (status = 'scheduled' AND publish_at IS NULL)
   OR (status <> 'scheduled' AND publish_at IS NOT NULL)
   OR (status = 'published' AND published_at IS NULL);

-- @id cms.inv04
-- @dialects all
-- @desc current_version_id is the page's own highest version; pages with versions have one
SELECT p.id
FROM pages p
WHERE (p.current_version_id IS NOT NULL AND NOT EXISTS (
         SELECT 1 FROM page_versions v
         WHERE v.id = p.current_version_id AND v.page_id = p.id
           AND v.version_number = (SELECT MAX(v2.version_number) FROM page_versions v2 WHERE v2.page_id = p.id)))
   OR (p.current_version_id IS NULL AND EXISTS (SELECT 1 FROM page_versions v WHERE v.page_id = p.id));

-- @id cms.inv05
-- @dialects all
-- @desc version numbers of a page are contiguous
SELECT v.page_id
FROM page_versions v
GROUP BY v.page_id
HAVING MAX(v.version_number) - MIN(v.version_number) + 1 <> COUNT(*);

-- @id cms.inv06
-- @dialects all
-- @desc posts.comments_count equals approved comments
SELECT p.id FROM posts p
WHERE p.comments_count <> (
  SELECT COUNT(*) FROM comments c
  WHERE c.commentable_type = 'Post' AND c.commentable_id = p.id AND c.status = 1);

-- @id cms.inv07
-- @dialects all
-- @desc tags.taggings_count equals its taggings
SELECT t.id FROM tags t
WHERE t.taggings_count <> (SELECT COUNT(*) FROM taggings g WHERE g.tag_id = t.id);

-- @id cms.inv08
-- @dialects all
-- @desc a reply has the same commentable as its parent
SELECT c.id
FROM comments c JOIN comments p ON p.id = c.parent_id
WHERE c.commentable_type <> p.commentable_type OR c.commentable_id <> p.commentable_id;

-- @id cms.inv09
-- @dialects all
-- @desc every comment's commentable exists
SELECT c.id FROM comments c
WHERE (c.commentable_type = 'Post' AND NOT EXISTS (SELECT 1 FROM posts p WHERE p.id = c.commentable_id))
   OR (c.commentable_type = 'Page' AND NOT EXISTS (SELECT 1 FROM pages p WHERE p.id = c.commentable_id))
   OR c.commentable_type NOT IN ('Post', 'Page');

-- @id cms.inv10
-- @dialects all
-- @desc every tagging's taggable exists in the tag's site
SELECT g.id
FROM taggings g JOIN tags t ON t.id = g.tag_id
WHERE (g.taggable_type = 'Post' AND NOT EXISTS (
         SELECT 1 FROM posts x WHERE x.id = g.taggable_id AND x.site_id = t.site_id))
   OR (g.taggable_type = 'Page' AND NOT EXISTS (
         SELECT 1 FROM pages x WHERE x.id = g.taggable_id AND x.site_id = t.site_id))
   OR (g.taggable_type = 'Attachment' AND NOT EXISTS (
         SELECT 1 FROM attachments x WHERE x.id = g.taggable_id AND x.site_id = t.site_id))
   OR g.taggable_type NOT IN ('Post', 'Page', 'Attachment');

-- @id cms.inv11
-- @dialects all
-- @desc an attachment's attachable exists in the attachment's site
SELECT a.id FROM attachments a
WHERE (a.attachable_type IS NULL) <> (a.attachable_id IS NULL)
   OR (a.attachable_type = 'Post' AND NOT EXISTS (
         SELECT 1 FROM posts x WHERE x.id = a.attachable_id AND x.site_id = a.site_id))
   OR (a.attachable_type = 'Page' AND NOT EXISTS (
         SELECT 1 FROM pages x WHERE x.id = a.attachable_id AND x.site_id = a.site_id));

-- @id cms.inv12
-- @dialects all
-- @desc path_digest unique per site; page author belongs to the page's site
SELECT 'digest' AS kind, MIN(p.id) AS id
FROM pages p GROUP BY p.site_id, p.path_digest HAVING COUNT(*) > 1
UNION ALL
SELECT 'author' AS kind, p.id
FROM pages p JOIN authors a ON a.id = p.author_id
WHERE a.site_id <> p.site_id;
