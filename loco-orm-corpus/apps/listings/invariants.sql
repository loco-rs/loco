-- listings invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id listings.inv01
-- @dialects all
-- @desc every price history row has a positive price
SELECT "id" FROM "price_history" WHERE "price_cents" <= 0;

-- @id listings.inv02
-- @dialects all
-- @desc a listing always has a positive price and a known city
SELECT "id" FROM "listings" WHERE "price_cents" <= 0 OR "city" = '';

-- @id listings.inv03
-- @dialects postgres
-- @desc no two availabilities of one listing overlap
SELECT "a"."id", "b"."id" FROM "availabilities" "a"
JOIN "availabilities" "b" ON "a"."listing_id" = "b"."listing_id" AND "a"."id" < "b"."id"
WHERE "a"."period" && "b"."period";
