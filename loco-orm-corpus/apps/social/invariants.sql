-- social invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10. All portable.

-- @id social.inv01
-- @dialects all
-- @desc followers_count / following_count equal accepted follows in / out
SELECT u.id FROM users u
WHERE u.followers_count <> (SELECT COUNT(*) FROM follows f
                            WHERE f.followee_id = u.id AND f.status = 'accepted')
   OR u.following_count <> (SELECT COUNT(*) FROM follows f
                            WHERE f.follower_id = u.id AND f.status = 'accepted');

-- @id social.inv02
-- @dialects all
-- @desc posts_count equals the user's non-deleted posts
SELECT u.id FROM users u
WHERE u.posts_count <> (SELECT COUNT(*) FROM posts p
                        WHERE p.author_id = u.id AND p.deleted_at IS NULL);

-- @id social.inv03
-- @dialects all
-- @desc likes_count equals the post's likes
SELECT p.id FROM posts p
WHERE p.likes_count <> (SELECT COUNT(*) FROM likes l WHERE l.post_id = p.id);

-- @id social.inv04
-- @dialects all
-- @desc replies_count equals non-deleted direct replies
SELECT p.id FROM posts p
WHERE p.replies_count <> (SELECT COUNT(*) FROM posts r
                          WHERE r.reply_to_id = p.id AND r.deleted_at IS NULL);

-- @id social.inv05
-- @dialects all
-- @desc reposts_count equals reposts of the post
SELECT p.id FROM posts p
WHERE p.reposts_count <> (SELECT COUNT(*) FROM posts r WHERE r.repost_of_id = p.id);

-- @id social.inv06
-- @dialects all
-- @desc accepted <=> accepted_at set
SELECT f.id FROM follows f
WHERE (f.status = 'accepted' AND f.accepted_at IS NULL)
   OR (f.status <> 'accepted' AND f.accepted_at IS NOT NULL);

-- @id social.inv07
-- @dialects all
-- @desc no follow between users with a block in either direction
SELECT f.id FROM follows f
WHERE EXISTS (SELECT 1 FROM blocks b
              WHERE (b.blocker_id = f.follower_id AND b.blocked_id = f.followee_id)
                 OR (b.blocker_id = f.followee_id AND b.blocked_id = f.follower_id));

-- @id social.inv08
-- @dialects all
-- @desc a set root_id of a reply equals the parent's root (or the parent when it is a root); reposts have no root
-- root_id may be NULL after the original root was hard-deleted (FK SET NULL),
-- so a NULL root_id on a reply is not checked.
SELECT c.id
FROM posts c
LEFT JOIN posts p ON p.id = c.reply_to_id
WHERE (c.reply_to_id IS NOT NULL AND c.root_id IS NOT NULL
       AND c.root_id <> COALESCE(p.root_id, p.id))
   OR (c.repost_of_id IS NOT NULL AND c.root_id IS NOT NULL);

-- @id social.inv09
-- @dialects all
-- @desc hashtags.posts_count equals post_hashtags rows
SELECT h.id FROM hashtags h
WHERE h.posts_count <> (SELECT COUNT(*) FROM post_hashtags ph WHERE ph.hashtag_id = h.id);

-- @id social.inv10
-- @dialects all
-- @desc tombstoned posts have no body, hashtags or mentions
SELECT p.id FROM posts p
WHERE p.deleted_at IS NOT NULL
  AND (p.body IS NOT NULL
       OR EXISTS (SELECT 1 FROM post_hashtags ph WHERE ph.post_id = p.id)
       OR EXISTS (SELECT 1 FROM mentions m WHERE m.post_id = p.id));

-- @id social.inv11
-- @dialects all
-- @desc timeline entry author_id and created_at match the post
SELECT t.user_id, t.post_id
FROM timeline_entries t JOIN posts p ON p.id = t.post_id
WHERE t.author_id <> p.author_id OR t.created_at <> p.created_at;

-- @id social.inv12
-- @dialects all
-- @desc no like across a block in either direction
SELECT l.id
FROM likes l JOIN posts p ON p.id = l.post_id
WHERE EXISTS (SELECT 1 FROM blocks b
              WHERE (b.blocker_id = p.author_id AND b.blocked_id = l.user_id)
                 OR (b.blocker_id = l.user_id AND b.blocked_id = p.author_id));

-- @id social.inv13
-- @dialects all
-- @desc a pending follow targets a private user
SELECT f.id
FROM follows f JOIN users u ON u.id = f.followee_id
WHERE f.status = 'pending' AND u.private = FALSE;
