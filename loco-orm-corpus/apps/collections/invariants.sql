-- collections invariants. Each query returns zero rows at any quiescent point.

-- @id collections.inv01
-- @dialects postgres,sqlite
-- @desc every loan points at an existing book and reader
SELECT l."id" FROM "loans" l
WHERE NOT EXISTS (SELECT 1 FROM "books" b WHERE b."id" = l."book_id")
   OR NOT EXISTS (SELECT 1 FROM "readers" r WHERE r."id" = l."reader_id");

-- @id collections.inv02
-- @dialects postgres,sqlite
-- @desc pages is never negative
SELECT "id" FROM "books" WHERE "pages" < 0;
