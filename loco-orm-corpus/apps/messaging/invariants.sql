-- messaging invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Every query must return zero rows at any quiescent point (see the INV note
-- in SPEC §4 for M34 and for conversation 'acme-drifted' before M33; the
-- harness excludes the conversation id 00000000-0000-4000-8000-0001000000cf
-- = A(207) by binding :drifted_id, or passes an id that matches nothing).
-- Portability: identifiers are double-quoted (ANSI). On MySQL run with
--   SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES');
-- Booleans use TRUE/FALSE literals.
-- messaging.inv03's R6 part (dm_key equals the sorted member ids) is checked by the
-- harness in application code.

-- @id messaging.inv01
-- @dialects all
-- @desc conversation counters match messages
-- @params :drifted_id=uuid
SELECT c."id"
FROM "conversations" c
LEFT JOIN (
  SELECT "conversation_id", COUNT(*) AS n, MAX("seq") AS mx
  FROM "messages" GROUP BY "conversation_id"
) m ON m."conversation_id" = c."id"
LEFT JOIN "messages" lm
  ON lm."conversation_id" = c."id" AND lm."seq" = m.mx
WHERE c."id" <> :drifted_id
  AND ( c."message_count" <> COALESCE(m.n, 0)
     OR c."last_message_seq" <> COALESCE(m.mx, 0)
     OR (m.mx IS NULL AND c."last_message_at" IS NOT NULL)
     OR (m.mx IS NOT NULL AND (c."last_message_at" IS NULL
                               OR c."last_message_at" <> lm."created_at")));

-- @id messaging.inv02
-- @dialects all
-- @desc seq values are exactly 1..last_message_seq (not after M34)
-- @params :drifted_id=uuid
SELECT c."id"
FROM "conversations" c
LEFT JOIN (
  SELECT "conversation_id", COUNT(*) AS n, MIN("seq") AS mn, MAX("seq") AS mx
  FROM "messages" GROUP BY "conversation_id"
) m ON m."conversation_id" = c."id"
WHERE c."id" <> :drifted_id
  AND ( (m.n IS NOT NULL AND (m.mn <> 1 OR m.mx <> m.n))
     OR COALESCE(m.mx, 0) <> c."last_message_seq");
-- The unique key (conversation_id, seq) makes min = 1 and max = count sufficient.

-- @id messaging.inv03
-- @dialects all
-- @desc dm iff dm_key, and a DM has exactly two members
SELECT c."id"
FROM "conversations" c
LEFT JOIN (
  SELECT "conversation_id", COUNT(*) AS n FROM "memberships" GROUP BY "conversation_id"
) mb ON mb."conversation_id" = c."id"
WHERE (c."kind" = 'dm' AND (c."dm_key" IS NULL OR COALESCE(mb.n, 0) <> 2))
   OR (c."kind" <> 'dm' AND c."dm_key" IS NOT NULL);

-- @id messaging.inv04
-- @dialects all
-- @desc reply parent in same conversation and not itself a reply
SELECT r."id"
FROM "messages" r
JOIN "messages" p ON p."id" = r."parent_id"
WHERE p."conversation_id" <> r."conversation_id"
   OR p."parent_id" IS NOT NULL;

-- @id messaging.inv05
-- @dialects all
-- @desc reply_count equals non-deleted replies
SELECT p."id"
FROM "messages" p
LEFT JOIN (
  SELECT "parent_id", COUNT(*) AS n FROM "messages"
  WHERE "parent_id" IS NOT NULL AND "deleted_at" IS NULL
  GROUP BY "parent_id"
) r ON r."parent_id" = p."id"
WHERE p."reply_count" <> COALESCE(r.n, 0);

-- @id messaging.inv06
-- @dialects all
-- @desc deleted messages have no body, mentions or reactions
SELECT m."id" FROM "messages" m
WHERE m."deleted_at" IS NOT NULL
  AND ( m."body" IS NOT NULL
     OR EXISTS (SELECT 1 FROM "mentions" x WHERE x."message_id" = m."id")
     OR EXISTS (SELECT 1 FROM "reactions" x WHERE x."message_id" = m."id"));

-- @id messaging.inv07
-- @dialects all
-- @desc last_read_seq within 0..last_message_seq
SELECT mb."conversation_id", mb."user_id"
FROM "memberships" mb
JOIN "conversations" c ON c."id" = mb."conversation_id"
WHERE mb."last_read_seq" < 0 OR mb."last_read_seq" > c."last_message_seq";

-- @id messaging.inv08
-- @dialects all
-- @desc conversations with members have an owner
SELECT "conversation_id"
FROM "memberships"
GROUP BY "conversation_id"
HAVING SUM(CASE WHEN "role" = 'owner' THEN 1 ELSE 0 END) = 0;

-- @id messaging.inv09
-- @dialects all
-- @desc edits numbered 1..n; edited_at iff edits, equal to last edit
SELECT m."id"
FROM "messages" m
LEFT JOIN (
  SELECT "message_id", COUNT(*) AS n, MIN("edit_no") AS mn, MAX("edit_no") AS mx
  FROM "message_edits" GROUP BY "message_id"
) e ON e."message_id" = m."id"
LEFT JOIN "message_edits" le ON le."message_id" = m."id" AND le."edit_no" = e.mx
WHERE (e.n IS NULL AND m."edited_at" IS NOT NULL)
   OR (e.n IS NOT NULL AND (e.mn <> 1 OR e.mx <> e.n
                            OR m."edited_at" IS NULL
                            OR m."edited_at" <> le."edited_at"));

-- @id messaging.inv10
-- @dialects all
-- @desc deactivated users have no devices or memberships
SELECT u."id" FROM "users" u
WHERE u."deactivated_at" IS NOT NULL
  AND ( EXISTS (SELECT 1 FROM "devices" d WHERE d."user_id" = u."id")
     OR EXISTS (SELECT 1 FROM "memberships" mb WHERE mb."user_id" = u."id"));

-- @id messaging.inv11
-- @dialects all
-- @desc created_at non-decreasing in seq
SELECT a."id"
FROM "messages" a
JOIN "messages" b
  ON b."conversation_id" = a."conversation_id" AND b."seq" = a."seq" + 1
WHERE b."created_at" < a."created_at";
-- Consecutive seqs only; with the M34 gap the pair across the gap is not checked.

-- @id messaging.inv12
-- @dialects postgres
-- @desc sha256 is 64 lowercase hex characters
SELECT "id" FROM "attachments"
WHERE LENGTH("sha256") <> 64
   OR "sha256" <> LOWER("sha256")
   OR LENGTH(TRIM(TRANSLATE("sha256", '0123456789abcdef', '                '))) <> 0;

-- @id messaging.inv12
-- @dialects mysql
-- @desc sha256 is 64 lowercase hex characters
SELECT "id" FROM "attachments"
WHERE CHAR_LENGTH("sha256") <> 64
   OR NOT REGEXP_LIKE("sha256", '^[0-9a-f]{64}$', 'c');

-- @id messaging.inv12
-- @dialects sqlite
-- @desc sha256 is 64 lowercase hex characters
SELECT "id" FROM "attachments"
WHERE LENGTH("sha256") <> 64
   OR "sha256" GLOB '*[^0-9a-f]*';
-- [D] MySQL has no TRANSLATE and compares case-insensitively under the default
-- collation, hence REGEXP_LIKE with match type 'c' (case-sensitive).

-- @id messaging.inv13
-- @dialects all
-- @desc mentions and reactions name users of the message's workspace
SELECT 'mention' AS t, x."message_id" AS k
FROM "mentions" x
JOIN "messages" m ON m."id" = x."message_id"
JOIN "conversations" c ON c."id" = m."conversation_id"
JOIN "users" u ON u."id" = x."user_id"
WHERE u."workspace_id" <> c."workspace_id"
UNION ALL
SELECT 'reaction', x."message_id"
FROM "reactions" x
JOIN "messages" m ON m."id" = x."message_id"
JOIN "conversations" c ON c."id" = m."conversation_id"
JOIN "users" u ON u."id" = x."user_id"
WHERE u."workspace_id" <> c."workspace_id";
