-- ledger invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Portability: identifiers are double-quoted (ANSI). On MySQL run with
--   SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES');
-- Booleans use TRUE/FALSE literals (SQLite >= 3.23, MySQL, PostgreSQL).
-- [D] On SQLite, decimal columns have NUMERIC affinity and arithmetic runs in
-- binary floating point; sums are compared with a tolerance of 0.00005 there.

-- @id ledger.inv01
-- @dialects postgres,mysql
-- @desc entries balance per journal and currency
SELECT "journal_id", "currency" FROM "entries"
GROUP BY "journal_id", "currency"
HAVING SUM("amount") <> 0;

-- @id ledger.inv01
-- @dialects sqlite
-- @desc entries balance per journal and currency
SELECT "journal_id", "currency" FROM "entries"
GROUP BY "journal_id", "currency"
HAVING ABS(SUM("amount")) > 0.00005;

-- @id ledger.inv02
-- @dialects all
-- @desc at least two entries per journal
SELECT j."id" FROM "journals" j
LEFT JOIN "entries" e ON e."journal_id" = j."id"
GROUP BY j."id"
HAVING COUNT(e."id") < 2;

-- @id ledger.inv03
-- @dialects all
-- @desc entry currency and book match the account
SELECT e."id"
FROM "entries" e
JOIN "accounts" a ON a."id" = e."account_id"
JOIN "journals" j ON j."id" = e."journal_id"
WHERE e."currency" <> a."currency" OR a."book_id" <> j."book_id";

-- @id ledger.inv04
-- @dialects postgres,mysql
-- @desc cached balance and count match posted entries
SELECT a."id"
FROM "accounts" a
LEFT JOIN (
  SELECT e."account_id", SUM(e."amount") AS s, COUNT(*) AS n
  FROM "entries" e JOIN "journals" j ON j."id" = e."journal_id"
  WHERE j."status" = 'posted'
  GROUP BY e."account_id"
) t ON t."account_id" = a."id"
WHERE a."balance" <> COALESCE(t.s, 0)
   OR a."entries_count" <> COALESCE(t.n, 0);

-- @id ledger.inv04
-- @dialects sqlite
-- @desc cached balance and count match posted entries
SELECT a."id" FROM "accounts" a
LEFT JOIN (SELECT e."account_id", SUM(e."amount") AS s, COUNT(*) AS n
           FROM "entries" e JOIN "journals" j ON j."id" = e."journal_id"
           WHERE j."status" = 'posted' GROUP BY e."account_id") t
  ON t."account_id" = a."id"
WHERE ABS(a."balance" - COALESCE(t.s, 0)) > 0.00005
   OR a."entries_count" <> COALESCE(t.n, 0);

-- @id ledger.inv05
-- @dialects all
-- @desc no entries on headers or after an account was closed
SELECT e."id"
FROM "entries" e
JOIN "accounts" a ON a."id" = e."account_id"
JOIN "journals" j ON j."id" = e."journal_id"
WHERE a."is_header" = TRUE
   OR (a."closed_at" IS NOT NULL AND j."created_at" > a."closed_at");

-- @id ledger.inv06
-- @dialects all
-- @desc journal date lies in its period of the same book
SELECT j."id"
FROM "journals" j JOIN "periods" p ON p."id" = j."period_id"
WHERE p."book_id" <> j."book_id"
   OR j."effective_date" < p."starts_on"
   OR j."effective_date" > p."ends_on";

-- @id ledger.inv07
-- @dialects all
-- @desc closed periods hold no pending journals
SELECT j."id"
FROM "journals" j JOIN "periods" p ON p."id" = j."period_id"
WHERE p."status" = 'closed' AND j."status" = 'pending';

-- @id ledger.inv08
-- @dialects all
-- @desc posted_at iff posted
SELECT "id" FROM "journals"
WHERE ("status" = 'posted' AND "posted_at" IS NULL)
   OR ("status" <> 'posted' AND "posted_at" IS NOT NULL);

-- @id ledger.inv09
-- @dialects all
-- @desc no-negative accounts keep available >= 0
SELECT a."id"
FROM "accounts" a
LEFT JOIN (
  SELECT "account_id", SUM("amount") AS held FROM "holds"
  WHERE "status" = 'active' GROUP BY "account_id"
) h ON h."account_id" = a."id"
WHERE a."allow_negative" = FALSE
  AND (CASE WHEN a."kind" IN ('asset','expense') THEN a."balance" ELSE -a."balance" END)
      - COALESCE(h.held, 0) < 0;

-- @id ledger.inv10
-- @dialects all
-- @desc overdraft groups non-negative in sum
SELECT a."overdraft_group"
FROM "accounts" a
WHERE a."overdraft_group" IS NOT NULL
GROUP BY a."book_id", a."overdraft_group"
HAVING SUM(CASE WHEN a."kind" IN ('asset','expense') THEN a."balance" ELSE -a."balance" END) < 0;

-- @id ledger.inv11
-- @dialects postgres,mysql
-- @desc amounts respect the currency's minor units
SELECT e."id"
FROM "entries" e JOIN "currencies" c ON c."code" = e."currency"
WHERE e."amount" <> ROUND(e."amount", c."minor_units");

-- @id ledger.inv11
-- @dialects sqlite
-- @desc amounts respect the currency's minor units
SELECT e."id" FROM "entries" e JOIN "currencies" c ON c."code" = e."currency"
WHERE ABS(e."amount" - ROUND(e."amount", c."minor_units")) > 0.00005;

-- @id ledger.inv12
-- @dialects all
-- @desc journal_id iff captured
SELECT "id" FROM "holds"
WHERE ("status" = 'captured' AND "journal_id" IS NULL)
   OR ("status" <> 'captured' AND "journal_id" IS NOT NULL);

-- @id ledger.inv13a
-- @dialects all
-- @desc snapshots equal the live sum at as_of
SELECT s."account_id", s."as_of"
FROM "balance_snapshots" s
LEFT JOIN (
  SELECT s2."account_id", s2."as_of", SUM(e."amount") AS total, COUNT(e."id") AS n
  FROM "balance_snapshots" s2
  JOIN "entries" e ON e."account_id" = s2."account_id"
  JOIN "journals" j ON j."id" = e."journal_id"
  WHERE j."status" = 'posted' AND j."effective_date" <= s2."as_of"
  GROUP BY s2."account_id", s2."as_of"
) live ON live."account_id" = s."account_id" AND live."as_of" = s."as_of"
WHERE s."balance" <> COALESCE(live.total, 0)
   OR s."entries_count" <> COALESCE(live.n, 0);

-- @id ledger.inv13b
-- @dialects all
-- @desc every closed period has its snapshots
SELECT DISTINCT p."id", e."account_id"
FROM "periods" p
JOIN "accounts" a ON a."book_id" = p."book_id" AND a."is_header" = FALSE
JOIN "entries" e ON e."account_id" = a."id"
JOIN "journals" j ON j."id" = e."journal_id"
WHERE p."status" = 'closed'
  AND j."status" = 'posted'
  AND j."effective_date" <= p."ends_on"
  AND NOT EXISTS (
    SELECT 1 FROM "balance_snapshots" s
    WHERE s."account_id" = e."account_id" AND s."as_of" = p."ends_on");

-- @id ledger.inv13c
-- @dialects all
-- @desc no snapshot at an open period's end
SELECT s."account_id", s."as_of"
FROM "balance_snapshots" s
JOIN "accounts" a ON a."id" = s."account_id"
JOIN "periods" p ON p."book_id" = a."book_id" AND p."ends_on" = s."as_of"
WHERE p."status" = 'open';

-- @id ledger.inv14
-- @dialects all
-- @desc reversals mirror the reversed journal
SELECT r."id"
FROM "journals" r
JOIN "entries" re ON re."journal_id" = r."id"
WHERE r."reverses_id" IS NOT NULL
  AND NOT EXISTS (
    SELECT 1 FROM "entries" oe
    WHERE oe."journal_id" = r."reverses_id"
      AND oe."line_no" = re."line_no"
      AND oe."account_id" = re."account_id"
      AND oe."amount" = -re."amount")
UNION ALL
SELECT r."id"
FROM "journals" r
WHERE r."reverses_id" IS NOT NULL
  AND (SELECT COUNT(*) FROM "entries" WHERE "journal_id" = r."id")
   <> (SELECT COUNT(*) FROM "entries" WHERE "journal_id" = r."reverses_id");

-- @id ledger.inv15
-- @dialects all
-- @desc periods of a book do not overlap
SELECT p1."id", p2."id"
FROM "periods" p1
JOIN "periods" p2 ON p2."book_id" = p1."book_id" AND p1."id" < p2."id"
WHERE p1."starts_on" <= p2."ends_on" AND p2."starts_on" <= p1."ends_on";
