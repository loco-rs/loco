-- booking invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Portability: identifiers are double-quoted (ANSI). On MySQL run with
--   SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES');
-- Booleans use TRUE/FALSE literals.
-- Date arithmetic is not portable, so the default text is PostgreSQL and
-- MySQL/SQLite variants follow where needed. SQLite timestamps are ISO-8601
-- TEXT; strftime/julianday parsing of 6 fractional digits is unverified.
-- booking.inv11 (local_date agrees with starts_at in the location zone) is checked
-- by the harness in application code; it has no SQL form here.

-- @id booking.inv01
-- @dialects all
-- @desc live bookings own exactly their occupancy slots; dead ones own none
SELECT b."id"
FROM "bookings" b
JOIN "services" s ON s."id" = b."service_id"
LEFT JOIN (
  SELECT "booking_id", COUNT(*) AS n FROM "booking_slots" GROUP BY "booking_id"
) x ON x."booking_id" = b."id"
WHERE (b."status" IN ('held','confirmed','completed','no_show')
       AND COALESCE(x.n, 0) <> (s."duration_minutes" + s."buffer_minutes") / 15)
   OR (b."status" IN ('cancelled','expired') AND COALESCE(x.n, 0) <> 0);

-- @id booking.inv02
-- @dialects postgres
-- @desc slot rows match their booking's resource and occupancy
SELECT bs."resource_id", bs."slot_start"
FROM "booking_slots" bs
JOIN "bookings" b ON b."id" = bs."booking_id"
JOIN "services" s ON s."id" = b."service_id"
WHERE bs."resource_id" <> b."resource_id"
   OR bs."slot_start" < b."starts_at"
   OR bs."slot_start" >= b."ends_at" + s."buffer_minutes" * INTERVAL '1 minute';

-- @id booking.inv02
-- @dialects mysql
-- @desc slot rows match their booking's resource and occupancy
SELECT bs."resource_id", bs."slot_start"
FROM "booking_slots" bs
JOIN "bookings" b ON b."id" = bs."booking_id"
JOIN "services" s ON s."id" = b."service_id"
WHERE bs."resource_id" <> b."resource_id"
   OR bs."slot_start" < b."starts_at"
   OR bs."slot_start" >= TIMESTAMPADD(MINUTE, s."buffer_minutes", b."ends_at");

-- @id booking.inv02
-- @dialects sqlite
-- @desc slot rows match their booking's resource and occupancy
SELECT bs."resource_id", bs."slot_start"
FROM "booking_slots" bs
JOIN "bookings" b ON b."id" = bs."booking_id"
JOIN "services" s ON s."id" = b."service_id"
WHERE bs."resource_id" <> b."resource_id"
   OR julianday(bs."slot_start") < julianday(b."starts_at")
   OR julianday(bs."slot_start") >= julianday(b."ends_at") + s."buffer_minutes" / 1440.0;

-- @id booking.inv03
-- @dialects all
-- @desc hold_expires_at iff held; cancelled_at iff cancelled
SELECT "id" FROM "bookings"
WHERE ("status" = 'held' AND "hold_expires_at" IS NULL)
   OR ("status" <> 'held' AND "hold_expires_at" IS NOT NULL)
   OR ("status" = 'cancelled' AND "cancelled_at" IS NULL)
   OR ("status" <> 'cancelled' AND "cancelled_at" IS NOT NULL);

-- @id booking.inv04
-- @dialects postgres
-- @desc duration equals the service's duration
SELECT b."id"
FROM "bookings" b JOIN "services" s ON s."id" = b."service_id"
WHERE b."ends_at" <> b."starts_at" + s."duration_minutes" * INTERVAL '1 minute';

-- @id booking.inv04
-- @dialects mysql
-- @desc duration equals the service's duration
SELECT b."id"
FROM "bookings" b JOIN "services" s ON s."id" = b."service_id"
WHERE b."ends_at" <> TIMESTAMPADD(MINUTE, s."duration_minutes", b."starts_at");

-- @id booking.inv04
-- @dialects sqlite
-- @desc duration equals the service's duration
SELECT b."id"
FROM "bookings" b JOIN "services" s ON s."id" = b."service_id"
WHERE CAST(ROUND((julianday(b."ends_at") - julianday(b."starts_at")) * 1440) AS INTEGER)
      <> s."duration_minutes";

-- @id booking.inv05
-- @dialects postgres
-- @desc starts and slots on the 15-minute grid
SELECT 'bookings' AS t, CAST("id" AS VARCHAR(20)) AS k FROM "bookings"
WHERE CAST(EXTRACT(MINUTE FROM "starts_at") AS INTEGER) % 15 <> 0
   OR EXTRACT(SECOND FROM "starts_at") <> 0
UNION ALL
SELECT 'booking_slots', CAST("booking_id" AS VARCHAR(20)) FROM "booking_slots"
WHERE CAST(EXTRACT(MINUTE FROM "slot_start") AS INTEGER) % 15 <> 0
   OR EXTRACT(SECOND FROM "slot_start") <> 0;
-- PostgreSQL EXTRACT(SECOND) includes the fraction, so it also catches microseconds.

-- @id booking.inv05
-- @dialects mysql
-- @desc starts and slots on the 15-minute grid
SELECT 'bookings' AS t, CAST("id" AS CHAR) AS k FROM "bookings"
WHERE MINUTE("starts_at") % 15 <> 0 OR SECOND("starts_at") <> 0
   OR MICROSECOND("starts_at") <> 0
UNION ALL
SELECT 'booking_slots', CAST("booking_id" AS CHAR) FROM "booking_slots"
WHERE MINUTE("slot_start") % 15 <> 0 OR SECOND("slot_start") <> 0
   OR MICROSECOND("slot_start") <> 0;

-- @id booking.inv05
-- @dialects sqlite
-- @desc starts and slots on the 15-minute grid
SELECT 'bookings' AS t, CAST("id" AS TEXT) AS k FROM "bookings"
WHERE CAST(strftime('%M', "starts_at") AS INTEGER) % 15 <> 0
   OR strftime('%f', "starts_at") <> '00.000'
UNION ALL
SELECT 'booking_slots', CAST("booking_id" AS TEXT) FROM "booking_slots"
WHERE CAST(strftime('%M', "slot_start") AS INTEGER) % 15 <> 0
   OR strftime('%f', "slot_start") <> '00.000';
-- [D] SQLite %f has millisecond precision only; sub-millisecond residue is not caught.

-- @id booking.inv06
-- @dialects all
-- @desc service and resource at the same location
SELECT b."id"
FROM "bookings" b
JOIN "services" s ON s."id" = b."service_id"
JOIN "resources" r ON r."id" = b."resource_id"
WHERE s."location_id" <> r."location_id";

-- @id booking.inv07
-- @dialects all
-- @desc no two live bookings of a resource overlap (half-open, no buffers)
SELECT a."id", b."id"
FROM "bookings" a
JOIN "bookings" b
  ON b."resource_id" = a."resource_id" AND b."id" > a."id"
 AND a."starts_at" < b."ends_at" AND b."starts_at" < a."ends_at"
WHERE a."status" IN ('held','confirmed','completed','no_show')
  AND b."status" IN ('held','confirmed','completed','no_show');

-- @id booking.inv08
-- @dialects all
-- @desc waitlist positions are 1..n per (resource, local_date)
SELECT "resource_id", "local_date"
FROM "waitlist_entries"
GROUP BY "resource_id", "local_date"
HAVING MIN("position") <> 1 OR MAX("position") <> COUNT(*);
-- The unique key on (resource_id, local_date, position) makes min=1 and max=count sufficient.

-- @id booking.inv09
-- @dialects postgres,sqlite
-- @desc customer e-mail has no ASCII upper-case letter
SELECT "id" FROM "customers"
WHERE "email" <> LOWER("email");

-- @id booking.inv09
-- @dialects mysql
-- @desc customer e-mail has no ASCII upper-case letter
SELECT "id" FROM "customers"
WHERE CAST("email" AS BINARY) <> CAST(LOWER("email") AS BINARY);
-- [D] MySQL's default collation is case-insensitive, so the plain comparison never fires there.
-- LOWER also folds non-ASCII letters on some dialects; anchors and generated e-mails are ASCII.

-- @id booking.inv10
-- @dialects all
-- @desc series weekday/day_of_month match freq
SELECT "id" FROM "series"
WHERE ("freq" = 'weekly'  AND ("weekday" IS NULL OR "weekday" NOT BETWEEN 1 AND 7))
   OR ("freq" <> 'weekly' AND "weekday" IS NOT NULL)
   OR ("freq" = 'monthly' AND ("day_of_month" IS NULL OR "day_of_month" NOT BETWEEN 1 AND 31))
   OR ("freq" <> 'monthly' AND "day_of_month" IS NOT NULL);
