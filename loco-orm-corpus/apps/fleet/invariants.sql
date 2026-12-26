-- fleet invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id fleet.inv01
-- @dialects all
-- @desc a vehicle has a positive daily price and at least one seat
SELECT "id" FROM "vehicles" WHERE "daily_cents" <= 0 OR "seats" <= 0;

-- @id fleet.inv02
-- @dialects all
-- @desc a reservation ends after it starts and never has a negative total
SELECT "id" FROM "reservations" WHERE "ends_at" <= "starts_at" OR "total_cents" < 0;

-- @id fleet.inv03
-- @dialects postgres
-- @desc no two bookings of one vehicle overlap
SELECT "a"."id", "b"."id" FROM "bookings" "a"
JOIN "bookings" "b" ON "a"."vehicle_id" = "b"."vehicle_id" AND "a"."id" < "b"."id"
WHERE "a"."period" && "b"."period";
