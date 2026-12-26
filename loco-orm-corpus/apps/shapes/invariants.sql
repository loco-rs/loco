-- shapes invariants. Each query returns zero rows at any quiescent point.

-- @id shapes.inv01
-- @dialects postgres,sqlite
-- @desc no word name exceeds the 255-character column limit
SELECT "id" FROM "words" WHERE LENGTH("name") > 255;

-- @id shapes.inv02
-- @dialects postgres,sqlite
-- @desc every moment row carries at least one temporal value
SELECT "id" FROM "moments"
WHERE "at" IS NULL AND "local" IS NULL AND "on_date" IS NULL AND "tod" IS NULL AND "tag" <> 'blank';
