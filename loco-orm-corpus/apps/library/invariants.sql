-- library invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id library.inv01
-- @dialects all
-- @desc a copy has at most one open loan
SELECT "copy_id" FROM "loans" WHERE "returned_at" IS NULL
GROUP BY "copy_id" HAVING COUNT(*) > 1;

-- @id library.inv02
-- @dialects all
-- @desc a copy with an open loan is on_loan
SELECT c."id" FROM "copies" c JOIN "loans" l ON l."copy_id" = c."id"
WHERE l."returned_at" IS NULL AND c."status" <> 'on_loan';

-- @id library.inv03
-- @dialects all
-- @desc every fine belongs to a returned loan
SELECT f."id" FROM "fines" f JOIN "loans" l ON l."id" = f."loan_id"
WHERE l."returned_at" IS NULL;

-- @id library.inv04
-- @dialects postgres
-- @desc patron fines equal the sum of their unpaid fines
SELECT p."id" FROM "patrons" p
WHERE p."fines" <> COALESCE((SELECT SUM(f."amount") FROM "fines" f JOIN "loans" l ON l."id" = f."loan_id"
                             WHERE l."patron_id" = p."id" AND f."paid" = FALSE), 0);

-- @id library.inv04
-- @dialects sqlite
-- @desc patron fines equal the sum of their unpaid fines
-- [D] SQLite decimals are floating point: compare with a tolerance of 0.00005.
SELECT p."id" FROM "patrons" p
WHERE ABS(p."fines" - COALESCE((SELECT SUM(f."amount") FROM "fines" f JOIN "loans" l ON l."id" = f."loan_id"
                                WHERE l."patron_id" = p."id" AND f."paid" = FALSE), 0)) > 0.00005;
