-- jobs invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Portability: identifiers are double-quoted (ANSI). On MySQL run with
--   SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES');
-- Booleans use TRUE/FALSE literals (SQLite >= 3.23, MySQL, PostgreSQL).

-- @id jobs.inv01
-- @dialects all
-- @desc claimed <=> locked
SELECT "id" FROM "jobs"
WHERE ("status" = 'claimed' AND ("locked_by" IS NULL OR "locked_at" IS NULL))
   OR ("status" <> 'claimed' AND ("locked_by" IS NOT NULL OR "locked_at" IS NOT NULL));

-- @id jobs.inv02
-- @dialects all
-- @desc terminal <=> finished_at
SELECT "id" FROM "jobs"
WHERE ("status" IN ('succeeded','failed','discarded','cancelled') AND "finished_at" IS NULL)
   OR ("status" NOT IN ('succeeded','failed','discarded','cancelled') AND "finished_at" IS NOT NULL);

-- @id jobs.inv03
-- @dialects all
-- @desc attempts within bounds
SELECT "id" FROM "jobs"
WHERE "attempts" < 0 OR "attempts" > "max_attempts";

-- @id jobs.inv04
-- @dialects all
-- @desc executions numbered 1..attempts
SELECT j."id"
FROM "jobs" j
LEFT JOIN (
  SELECT "job_id", COUNT(*) AS n, MAX("attempt") AS mx, MIN("attempt") AS mn
  FROM "job_executions" GROUP BY "job_id"
) e ON e."job_id" = j."id"
WHERE COALESCE(e.n, 0) <> j."attempts"
   OR COALESCE(e.mx, 0) <> j."attempts"
   OR (j."attempts" > 0 AND e.mn <> 1);

-- @id jobs.inv05
-- @dialects all
-- @desc one running execution iff claimed
SELECT j."id"
FROM "jobs" j
LEFT JOIN (
  SELECT "job_id", COUNT(*) AS n FROM "job_executions"
  WHERE "outcome" = 'running' GROUP BY "job_id"
) r ON r."job_id" = j."id"
WHERE COALESCE(r.n, 0) > 1
   OR (j."status" = 'claimed' AND COALESCE(r.n, 0) <> 1)
   OR (j."status" <> 'claimed' AND COALESCE(r.n, 0) <> 0);

-- @id jobs.inv06
-- @dialects all
-- @desc last execution outcome matches terminal status
SELECT j."id"
FROM "jobs" j
JOIN "job_executions" e ON e."job_id" = j."id" AND e."attempt" = j."attempts"
WHERE (j."status" = 'succeeded' AND e."outcome" <> 'ok')
   OR (j."status" = 'failed' AND e."outcome" NOT IN ('error','timeout'));

-- @id jobs.inv07
-- @dialects all
-- @desc result only on succeeded jobs
SELECT "id" FROM "jobs"
WHERE "result" IS NOT NULL AND "status" <> 'succeeded';

-- @id jobs.inv08
-- @dialects all
-- @desc batch counters match jobs
SELECT b."id"
FROM "batches" b
LEFT JOIN (
  SELECT "batch_id",
         COUNT(*) AS total,
         SUM(CASE WHEN "status" IN ('succeeded','failed','discarded','cancelled') THEN 0 ELSE 1 END) AS pending,
         SUM(CASE WHEN "status" IN ('failed','discarded') THEN 1 ELSE 0 END) AS failed
  FROM "jobs" WHERE "batch_id" IS NOT NULL GROUP BY "batch_id"
) c ON c."batch_id" = b."id"
WHERE b."total_jobs"   <> COALESCE(c.total, 0)
   OR b."pending_jobs" <> COALESCE(c.pending, 0)
   OR b."failed_jobs"  <> COALESCE(c.failed, 0);

-- @id jobs.inv09
-- @dialects all
-- @desc batch finished iff non-empty and nothing pending
SELECT "id" FROM "batches"
WHERE ("finished_at" IS NOT NULL AND ("total_jobs" = 0 OR "pending_jobs" <> 0))
   OR ("finished_at" IS NULL AND "total_jobs" > 0 AND "pending_jobs" = 0);

-- @id jobs.inv10
-- @dialects all
-- @desc blocked jobs wait on an unsucceeded parent
SELECT c."id"
FROM "jobs" c
LEFT JOIN "jobs" p ON p."id" = c."parent_job_id"
WHERE c."status" = 'blocked'
  AND (p."id" IS NULL OR p."status" = 'succeeded');

-- @id jobs.inv11
-- @dialects all
-- @desc per-queue concurrency limit
SELECT q."id"
FROM "queues" q
JOIN "jobs" j ON j."queue_id" = q."id" AND j."status" = 'claimed'
WHERE q."max_concurrency" IS NOT NULL
GROUP BY q."id", q."max_concurrency"
HAVING COUNT(*) > q."max_concurrency";

-- @id jobs.inv12
-- @dialects all
-- @desc running executions are open, others closed
SELECT "id" FROM "job_executions"
WHERE ("outcome" = 'running' AND ("finished_at" IS NOT NULL OR "duration_ms" IS NOT NULL))
   OR ("outcome" <> 'running' AND ("finished_at" IS NULL OR "duration_ms" IS NULL));

-- @id jobs.inv13
-- @dialects all
-- @desc recurring execution job has the task's class
SELECT x."id"
FROM "recurring_executions" x
JOIN "recurring_tasks" t ON t."id" = x."recurring_task_id"
JOIN "jobs" j ON j."id" = x."job_id"
WHERE j."job_class" <> t."job_class";

-- @id jobs.inv14
-- @dialects all
-- @desc waiting jobs hold no lock and are unfinished
SELECT "id" FROM "jobs"
WHERE "status" IN ('scheduled','ready','blocked')
  AND ("locked_by" IS NOT NULL OR "finished_at" IS NOT NULL);
