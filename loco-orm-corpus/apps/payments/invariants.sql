-- payments invariants. Each query returns zero rows at any quiescent point.

-- @id payments.inv01
-- @dialects postgres,sqlite
-- @desc payments.captured equals the sum of that payment's captures
SELECT p."id" FROM "payments" p
WHERE p."captured" <> COALESCE((SELECT SUM(c."amount") FROM "captures" c WHERE c."payment_id" = p."id"), 0);

-- @id payments.inv02
-- @dialects postgres,sqlite
-- @desc a payment is never captured beyond its amount
SELECT p."id" FROM "payments" p WHERE p."captured" > p."amount" OR p."captured" < 0;

-- @id payments.inv03
-- @dialects postgres,sqlite
-- @desc status agrees with the captured amount (captured = full, partial = some, authorized/void = none)
SELECT p."id" FROM "payments" p
WHERE (p."status" = 'captured' AND p."captured" <> p."amount")
   OR (p."status" = 'partial' AND (p."captured" <= 0 OR p."captured" >= p."amount"))
   OR (p."status" IN ('authorized', 'void') AND p."captured" <> 0);

-- @id payments.inv04
-- @dialects postgres,sqlite
-- @desc every payment's currency has an exponent row, and no rate is zero or negative
SELECT p."id" FROM "payments" p WHERE NOT EXISTS (SELECT 1 FROM "currencies" c WHERE c."code" = p."currency")
UNION ALL
SELECT r."id" FROM "fx_rates" r WHERE r."usd_per_unit" <= 0;
