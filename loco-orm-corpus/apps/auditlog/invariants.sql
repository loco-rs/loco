-- auditlog invariants. Each query returns zero rows at any quiescent point.

-- @id auditlog.inv01
-- @dialects postgres,sqlite
-- @desc seq numbers per stream are contiguous from 1
SELECT e."stream_id" FROM "events" e
GROUP BY e."stream_id"
HAVING MIN(e."seq") <> 1 OR MAX(e."seq") <> COUNT(*);

-- @id auditlog.inv02
-- @dialects postgres,sqlite
-- @desc a caused_by event exists and has a lower id (the causation graph is acyclic)
SELECT e."id" FROM "events" e
WHERE e."caused_by" IS NOT NULL
  AND (e."caused_by" >= e."id" OR NOT EXISTS (SELECT 1 FROM "events" c WHERE c."id" = e."caused_by"));

-- @id auditlog.inv03
-- @dialects postgres,sqlite
-- @desc occurred_at never decreases within a stream as seq grows
SELECT a."id" FROM "events" a JOIN "events" b
  ON b."stream_id" = a."stream_id" AND b."seq" = a."seq" + 1
WHERE b."occurred_at" < a."occurred_at";
