-- Corpus app: booking. Invariants from SPEC.md §4.
-- Every query must return zero rows at any quiescent point.
-- Portability: identifiers are double-quoted (ANSI). On MySQL run with
--   SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES');
-- Booleans use TRUE/FALSE literals.
-- Each query is preceded by "-- name: <id>". A block starting with
-- "-- variant <dialect>:" right after a query replaces it on that dialect;
-- the variant's SQL is on the following lines prefixed by "--| ".
-- Date arithmetic is not portable, so the default text is PostgreSQL and
-- MySQL/SQLite variants follow where needed. SQLite timestamps are ISO-8601
-- TEXT; strftime/julianday parsing of 6 fractional digits is unverified.
-- INV-B11 (local_date agrees with starts_at in the location zone) is checked
-- by the harness in application code; it has no SQL form here.

-- name: INV-B01 live bookings own exactly their occupancy slots; dead ones own none
SELECT b."id"
FROM "bookings" b
JOIN "services" s ON s."id" = b."service_id"
LEFT JOIN (
  SELECT "booking_id", COUNT(*) AS n FROM "booking_slots" GROUP BY "booking_id"
) x ON x."booking_id" = b."id"
WHERE (b."status" IN ('held','confirmed','completed','no_show')
       AND COALESCE(x.n, 0) <> (s."duration_minutes" + s."buffer_minutes") / 15)
   OR (b."status" IN ('cancelled','expired') AND COALESCE(x.n, 0) <> 0);

-- name: INV-B02 slot rows match their booking's resource and occupancy
SELECT bs."resource_id", bs."slot_start"
FROM "booking_slots" bs
JOIN "bookings" b ON b."id" = bs."booking_id"
JOIN "services" s ON s."id" = b."service_id"
WHERE bs."resource_id" <> b."resource_id"
   OR bs."slot_start" < b."starts_at"
   OR bs."slot_start" >= b."ends_at" + s."buffer_minutes" * INTERVAL '1 minute';
-- variant mysql:
--| SELECT bs."resource_id", bs."slot_start"
--| FROM "booking_slots" bs
--| JOIN "bookings" b ON b."id" = bs."booking_id"
--| JOIN "services" s ON s."id" = b."service_id"
--| WHERE bs."resource_id" <> b."resource_id"
--|    OR bs."slot_start" < b."starts_at"
--|    OR bs."slot_start" >= TIMESTAMPADD(MINUTE, s."buffer_minutes", b."ends_at");
-- variant sqlite:
--| SELECT bs."resource_id", bs."slot_start"
--| FROM "booking_slots" bs
--| JOIN "bookings" b ON b."id" = bs."booking_id"
--| JOIN "services" s ON s."id" = b."service_id"
--| WHERE bs."resource_id" <> b."resource_id"
--|    OR julianday(bs."slot_start") < julianday(b."starts_at")
--|    OR julianday(bs."slot_start") >= julianday(b."ends_at") + s."buffer_minutes" / 1440.0;

-- name: INV-B03 hold_expires_at iff held; cancelled_at iff cancelled
SELECT "id" FROM "bookings"
WHERE ("status" = 'held' AND "hold_expires_at" IS NULL)
   OR ("status" <> 'held' AND "hold_expires_at" IS NOT NULL)
   OR ("status" = 'cancelled' AND "cancelled_at" IS NULL)
   OR ("status" <> 'cancelled' AND "cancelled_at" IS NOT NULL);

-- name: INV-B04 duration equals the service's duration
SELECT b."id"
FROM "bookings" b JOIN "services" s ON s."id" = b."service_id"
WHERE b."ends_at" <> b."starts_at" + s."duration_minutes" * INTERVAL '1 minute';
-- variant mysql:
--| SELECT b."id"
--| FROM "bookings" b JOIN "services" s ON s."id" = b."service_id"
--| WHERE b."ends_at" <> TIMESTAMPADD(MINUTE, s."duration_minutes", b."starts_at");
-- variant sqlite:
--| SELECT b."id"
--| FROM "bookings" b JOIN "services" s ON s."id" = b."service_id"
--| WHERE CAST(ROUND((julianday(b."ends_at") - julianday(b."starts_at")) * 1440) AS INTEGER)
--|       <> s."duration_minutes";

-- name: INV-B05 starts and slots on the 15-minute grid
SELECT 'bookings' AS t, CAST("id" AS VARCHAR(20)) AS k FROM "bookings"
WHERE CAST(EXTRACT(MINUTE FROM "starts_at") AS INTEGER) % 15 <> 0
   OR EXTRACT(SECOND FROM "starts_at") <> 0
UNION ALL
SELECT 'booking_slots', CAST("booking_id" AS VARCHAR(20)) FROM "booking_slots"
WHERE CAST(EXTRACT(MINUTE FROM "slot_start") AS INTEGER) % 15 <> 0
   OR EXTRACT(SECOND FROM "slot_start") <> 0;
-- PostgreSQL EXTRACT(SECOND) includes the fraction, so it also catches microseconds.
-- variant mysql:
--| SELECT 'bookings' AS t, CAST("id" AS CHAR) AS k FROM "bookings"
--| WHERE MINUTE("starts_at") % 15 <> 0 OR SECOND("starts_at") <> 0
--|    OR MICROSECOND("starts_at") <> 0
--| UNION ALL
--| SELECT 'booking_slots', CAST("booking_id" AS CHAR) FROM "booking_slots"
--| WHERE MINUTE("slot_start") % 15 <> 0 OR SECOND("slot_start") <> 0
--|    OR MICROSECOND("slot_start") <> 0;
-- variant sqlite:
--| SELECT 'bookings' AS t, CAST("id" AS TEXT) AS k FROM "bookings"
--| WHERE CAST(strftime('%M', "starts_at") AS INTEGER) % 15 <> 0
--|    OR strftime('%f', "starts_at") <> '00.000'
--| UNION ALL
--| SELECT 'booking_slots', CAST("booking_id" AS TEXT) FROM "booking_slots"
--| WHERE CAST(strftime('%M', "slot_start") AS INTEGER) % 15 <> 0
--|    OR strftime('%f', "slot_start") <> '00.000';
-- [D] SQLite %f has millisecond precision only; sub-millisecond residue is not caught.

-- name: INV-B06 service and resource at the same location
SELECT b."id"
FROM "bookings" b
JOIN "services" s ON s."id" = b."service_id"
JOIN "resources" r ON r."id" = b."resource_id"
WHERE s."location_id" <> r."location_id";

-- name: INV-B07 no two live bookings of a resource overlap (half-open, no buffers)
SELECT a."id", b."id"
FROM "bookings" a
JOIN "bookings" b
  ON b."resource_id" = a."resource_id" AND b."id" > a."id"
 AND a."starts_at" < b."ends_at" AND b."starts_at" < a."ends_at"
WHERE a."status" IN ('held','confirmed','completed','no_show')
  AND b."status" IN ('held','confirmed','completed','no_show');

-- name: INV-B08 waitlist positions are 1..n per (resource, local_date)
SELECT "resource_id", "local_date"
FROM "waitlist_entries"
GROUP BY "resource_id", "local_date"
HAVING MIN("position") <> 1 OR MAX("position") <> COUNT(*);
-- The unique key on (resource_id, local_date, position) makes min=1 and max=count sufficient.

-- name: INV-B09 customer e-mail has no ASCII upper-case letter
SELECT "id" FROM "customers"
WHERE "email" <> LOWER("email");
-- variant mysql:
--| SELECT "id" FROM "customers"
--| WHERE CAST("email" AS BINARY) <> CAST(LOWER("email") AS BINARY);
-- [D] MySQL's default collation is case-insensitive, so the plain comparison never fires there.
-- LOWER also folds non-ASCII letters on some dialects; anchors and generated e-mails are ASCII.

-- name: INV-B10 series weekday/day_of_month match freq
SELECT "id" FROM "series"
WHERE ("freq" = 'weekly'  AND ("weekday" IS NULL OR "weekday" NOT BETWEEN 1 AND 7))
   OR ("freq" <> 'weekly' AND "weekday" IS NOT NULL)
   OR ("freq" = 'monthly' AND ("day_of_month" IS NULL OR "day_of_month" NOT BETWEEN 1 AND 31))
   OR ("freq" <> 'monthly' AND "day_of_month" IS NOT NULL);
