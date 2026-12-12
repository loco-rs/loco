-- newsdesk invariants. Each query returns zero rows at any quiescent point.

-- @id newsdesk.inv01
-- @dialects postgres,sqlite
-- @desc every story belongs to an existing desk
SELECT s."id" FROM "stories" s
WHERE NOT EXISTS (SELECT 1 FROM "desks" d WHERE d."id" = s."desk_id");

-- @id newsdesk.inv02
-- @dialects postgres,sqlite
-- @desc priority stays within 0..9
SELECT "id" FROM "stories" WHERE "priority" < 0 OR "priority" > 9;

-- @id newsdesk.inv03
-- @dialects postgres,sqlite
-- @desc generated title_len matches the title
SELECT "id" FROM "stories" WHERE "title_len" <> LENGTH("title");
