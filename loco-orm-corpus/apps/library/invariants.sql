-- library invariants. Each query returns zero rows at any quiescent point.

-- @id library.inv01
-- @dialects postgres,sqlite
-- @desc books.copies_count equals the number of copies
SELECT "id" FROM "books" b
WHERE "copies_count" <> (SELECT COUNT(*) FROM "copies" c WHERE c."book_id" = b."id");

-- @id library.inv02
-- @dialects postgres,sqlite
-- @desc a copy is loaned iff it has an unreturned loan
SELECT c."id" FROM "copies" c
WHERE (c."status" = 'loaned') <> EXISTS (SELECT 1 FROM "loans" l WHERE l."copy_id" = c."id" AND l."returned_at" IS NULL);
