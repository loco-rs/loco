-- ticketing invariants. Each query returns zero rows at any quiescent point.

-- @id ticketing.inv01
-- @dialects postgres,sqlite
-- @desc a seat is sold iff it has a ticket
SELECT s."id" FROM "seats" s
WHERE (s."status" = 'sold') <> EXISTS (SELECT 1 FROM "tickets" t WHERE t."seat_id" = s."id");

-- @id ticketing.inv02
-- @dialects postgres,sqlite
-- @desc events.sold_count equals the number of sold seats of the event
SELECT e."id" FROM "events" e
WHERE e."sold_count" <> (SELECT COUNT(*) FROM "seats" s WHERE s."event_id" = e."id" AND s."status" = 'sold');

-- @id ticketing.inv03
-- @dialects postgres,sqlite
-- @desc sold_count never exceeds capacity
SELECT "id" FROM "events" WHERE "sold_count" > "capacity";
