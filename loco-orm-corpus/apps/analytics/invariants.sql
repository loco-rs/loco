-- analytics invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id analytics.inv01
-- @dialects postgres
-- @desc occurred_on is the UTC date of occurred_at
SELECT e.id FROM events e WHERE e.occurred_on <> CAST(e.occurred_at AS date);

-- @id analytics.inv01
-- @dialects mysql
-- @desc occurred_on is the UTC date of occurred_at
SELECT e.id FROM events e WHERE e.occurred_on <> DATE(e.occurred_at);

-- @id analytics.inv01
-- @dialects sqlite
-- @desc occurred_on is the UTC date of occurred_at
SELECT e.id FROM events e WHERE e.occurred_on <> date(e.occurred_at);

-- @id analytics.inv02
-- @dialects all
-- @desc visit events_count and pageviews equal its events (bots included)
SELECT v.id
FROM visits v
LEFT JOIN (
  SELECT e.visit_id AS vid,
         COUNT(*) AS n,
         SUM(CASE WHEN e.name = 'pageview' THEN 1 ELSE 0 END) AS pv
  FROM events e GROUP BY e.visit_id
) s ON s.vid = v.id
WHERE v.events_count <> COALESCE(s.n, 0) OR v.pageviews <> COALESCE(s.pv, 0);

-- @id analytics.inv03
-- @dialects all
-- @desc event property and visitor equal its visit's
SELECT e.id
FROM events e JOIN visits v ON v.id = e.visit_id
WHERE e.property_id <> v.property_id OR e.visitor_id <> v.visitor_id;

-- @id analytics.inv04
-- @dialects postgres,mysql
-- @desc visit revenue equals the sum of its event revenue
SELECT v.id FROM visits v
WHERE v.revenue <> (SELECT COALESCE(SUM(e.revenue), 0) FROM events e WHERE e.visit_id = v.id);

-- @id analytics.inv04
-- @dialects sqlite
-- @desc visit revenue equals the sum of its event revenue (tolerance)
SELECT v.id FROM visits v
WHERE ABS(v.revenue - (SELECT COALESCE(SUM(e.revenue), 0) FROM events e WHERE e.visit_id = v.id)) > 0.00005;

-- @id analytics.inv05
-- @dialects all
-- @desc visitor visits_count and seen times agree with visits
SELECT r.id
FROM visitors r
LEFT JOIN (
  SELECT v.visitor_id AS rid, COUNT(*) AS n, MIN(v.started_at) AS first_start, MAX(v.started_at) AS last_start
  FROM visits v GROUP BY v.visitor_id
) s ON s.rid = r.id
WHERE r.visits_count <> COALESCE(s.n, 0)
   OR (s.rid IS NOT NULL AND (r.first_seen_at > s.first_start OR r.last_seen_at < s.last_start));

-- @id analytics.inv06
-- @dialects all
-- @desc a conversion's goal and visit belong to the same property
SELECT c.id
FROM goal_conversions c
JOIN goals g ON g.id = c.goal_id
JOIN visits v ON v.id = c.visit_id
WHERE g.property_id <> v.property_id;

-- @id analytics.inv07
-- @dialects all
-- @desc funnel step positions are 1..n
SELECT s.funnel_id
FROM funnel_steps s
GROUP BY s.funnel_id
HAVING MIN(s.position) <> 1 OR MAX(s.position) <> COUNT(*);

-- @id analytics.inv08
-- @dialects postgres
-- @desc pageviews total rollups equal non-bot pageview events per UTC day (days before NOW's day)
-- @params :now_day=date
-- :now_day is bound by the harness to the UTC date of NOW (apps/CONVENTIONS.md section 2).
SELECT r.property_id, r.day
FROM daily_rollups r
WHERE r.metric = 'pageviews' AND r.dimension = '' AND r.day < CAST(:now_day AS date)
  AND r.value <> (SELECT COUNT(*) FROM events e
                  WHERE e.property_id = r.property_id AND e.occurred_on = r.day
                    AND e.name = 'pageview' AND e.is_bot = FALSE);

-- @id analytics.inv08
-- @dialects mysql,sqlite
-- @desc pageviews total rollups equal non-bot pageview events per UTC day (days before NOW's day)
-- @params :now_day=date
-- :now_day is bound by the harness to the UTC date of NOW as 'YYYY-MM-DD'.
SELECT r.property_id, r.day
FROM daily_rollups r
WHERE r.metric = 'pageviews' AND r.dimension = '' AND r.day < :now_day
  AND r.value <> (SELECT COUNT(*) FROM events e
                  WHERE e.property_id = r.property_id AND e.occurred_on = r.day
                    AND e.name = 'pageview' AND e.is_bot = FALSE);

-- @id analytics.inv09
-- @dialects all
-- @desc import progress is consistent with status
SELECT j.id FROM import_jobs j
WHERE (j.total_rows IS NOT NULL AND j.imported_rows > j.total_rows)
   OR (j.status = 'completed' AND (j.total_rows IS NULL OR j.imported_rows <> j.total_rows OR j.finished_at IS NULL));

-- @id analytics.inv10
-- @dialects all
-- @desc ended_at, bounced and duration_s are NULL together
SELECT v.id FROM visits v
WHERE (v.ended_at IS NULL) <> (v.bounced IS NULL)
   OR (v.ended_at IS NULL) <> (v.duration_s IS NULL);

-- @id analytics.inv11
-- @dialects all
-- @desc every event's visit exists
SELECT e.id FROM events e
WHERE NOT EXISTS (SELECT 1 FROM visits v WHERE v.id = e.visit_id);
