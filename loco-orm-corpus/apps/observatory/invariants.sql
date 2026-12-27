-- observatory invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id observatory.inv01
-- @dialects all
-- @desc every sample belongs to a station and carries a non-negative value
SELECT s."id" FROM "samples" s LEFT JOIN "stations" st ON st."id" = s."station_id"
 WHERE st."id" IS NULL OR s."value" < 0;
