-- auction invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id auction.inv01
-- @dialects all
-- @desc bids_count equals the bid rows
SELECT a."id" FROM "auctions" a
WHERE a."bids_count" <> (SELECT COUNT(*) FROM "bids" b WHERE b."auction_id" = a."id");

-- @id auction.inv02
-- @dialects all
-- @desc watchers_count equals the watching rows
SELECT a."id" FROM "auctions" a
WHERE a."watchers_count" <> (SELECT COUNT(*) FROM "watchings" w WHERE w."auction_id" = a."id");

-- @id auction.inv03
-- @dialects all
-- @desc users.bids_count equals their bid rows
SELECT u."id" FROM "users" u
WHERE u."bids_count" <> (SELECT COUNT(*) FROM "bids" b WHERE b."bidder_id" = u."id");

-- @id auction.inv04
-- @dialects all
-- @desc the current price is the highest bid and the high bidder placed it
SELECT a."id" FROM "auctions" a
WHERE a."bids_count" > 0
  AND NOT EXISTS (SELECT 1 FROM "bids" b WHERE b."auction_id" = a."id"
                  AND b."amount_cents" = a."current_price_cents" AND b."bidder_id" = a."high_bidder_id"
                  AND b."amount_cents" = (SELECT MAX(x."amount_cents") FROM "bids" x WHERE x."auction_id" = a."id"));

-- @id auction.inv05
-- @dialects all
-- @desc a closed auction is sold only when the reserve was met
SELECT "id" FROM "auctions"
WHERE ("status" = 'sold' AND "reserve_price_cents" IS NOT NULL AND "current_price_cents" < "reserve_price_cents")
   OR ("status" = 'unsold' AND "reserve_price_cents" IS NOT NULL AND "current_price_cents" >= "reserve_price_cents" AND "bids_count" > 0);
