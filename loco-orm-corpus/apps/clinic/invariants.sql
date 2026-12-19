-- clinic invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id clinic.inv01
-- @dialects all
-- @desc a provider has at most one live appointment per start time
SELECT "provider_id", "starts_at" FROM "appointments" WHERE "status" <> 'cancelled'
GROUP BY "provider_id", "starts_at" HAVING COUNT(*) > 1;

-- @id clinic.inv02
-- @dialects all
-- @desc no two live appointments of one provider overlap
SELECT a."id" FROM "appointments" a JOIN "appointments" b
  ON a."provider_id" = b."provider_id" AND a."id" < b."id"
 AND a."starts_at" < b."ends_at" AND b."starts_at" < a."ends_at"
WHERE a."status" <> 'cancelled' AND b."status" <> 'cancelled';

-- @id clinic.inv03
-- @dialects all
-- @desc a cancelled appointment records when, a live one does not
SELECT "id" FROM "appointments"
WHERE ("status" = 'cancelled') <> ("cancelled_at" IS NOT NULL);
