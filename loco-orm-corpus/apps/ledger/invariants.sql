-- Corpus app: ledger. Invariants from SPEC.md §4.
-- Every query must return zero rows at any quiescent point.
-- Portability: identifiers are double-quoted (ANSI). On MySQL run with
--   SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES');
-- Booleans use TRUE/FALSE literals (SQLite >= 3.23, MySQL, PostgreSQL).
-- Each query is preceded by "-- name: <id>". A block starting with
-- "-- variant <dialect>:" right after a query replaces it on that dialect;
-- the variant's SQL is on the following lines prefixed by "--| ".
-- [D] On SQLite, decimal columns have NUMERIC affinity and arithmetic runs in
-- binary floating point; sums are compared with a tolerance of 0.00005 there.

-- name: INV-G01 entries balance per journal and currency
SELECT "journal_id", "currency" FROM "entries"
GROUP BY "journal_id", "currency"
HAVING SUM("amount") <> 0;
-- variant sqlite:
--| SELECT "journal_id", "currency" FROM "entries"
--| GROUP BY "journal_id", "currency"
--| HAVING ABS(SUM("amount")) > 0.00005;

-- name: INV-G02 at least two entries per journal
SELECT j."id" FROM "journals" j
LEFT JOIN "entries" e ON e."journal_id" = j."id"
GROUP BY j."id"
HAVING COUNT(e."id") < 2;

-- name: INV-G03 entry currency and book match the account
SELECT e."id"
FROM "entries" e
JOIN "accounts" a ON a."id" = e."account_id"
JOIN "journals" j ON j."id" = e."journal_id"
WHERE e."currency" <> a."currency" OR a."book_id" <> j."book_id";

-- name: INV-G04 cached balance and count match posted entries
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
-- variant sqlite:
--| SELECT a."id" FROM "accounts" a
--| LEFT JOIN (SELECT e."account_id", SUM(e."amount") AS s, COUNT(*) AS n
--|            FROM "entries" e JOIN "journals" j ON j."id" = e."journal_id"
--|            WHERE j."status" = 'posted' GROUP BY e."account_id") t
--|   ON t."account_id" = a."id"
--| WHERE ABS(a."balance" - COALESCE(t.s, 0)) > 0.00005
--|    OR a."entries_count" <> COALESCE(t.n, 0);

-- name: INV-G05 no entries on headers or after an account was closed
SELECT e."id"
FROM "entries" e
JOIN "accounts" a ON a."id" = e."account_id"
JOIN "journals" j ON j."id" = e."journal_id"
WHERE a."is_header" = TRUE
   OR (a."closed_at" IS NOT NULL AND j."created_at" > a."closed_at");

-- name: INV-G06 journal date lies in its period of the same book
SELECT j."id"
FROM "journals" j JOIN "periods" p ON p."id" = j."period_id"
WHERE p."book_id" <> j."book_id"
   OR j."effective_date" < p."starts_on"
   OR j."effective_date" > p."ends_on";

-- name: INV-G07 closed periods hold no pending journals
SELECT j."id"
FROM "journals" j JOIN "periods" p ON p."id" = j."period_id"
WHERE p."status" = 'closed' AND j."status" = 'pending';

-- name: INV-G08 posted_at iff posted
SELECT "id" FROM "journals"
WHERE ("status" = 'posted' AND "posted_at" IS NULL)
   OR ("status" <> 'posted' AND "posted_at" IS NOT NULL);

-- name: INV-G09 no-negative accounts keep available >= 0
SELECT a."id"
FROM "accounts" a
LEFT JOIN (
  SELECT "account_id", SUM("amount") AS held FROM "holds"
  WHERE "status" = 'active' GROUP BY "account_id"
) h ON h."account_id" = a."id"
WHERE a."allow_negative" = FALSE
  AND (CASE WHEN a."kind" IN ('asset','expense') THEN a."balance" ELSE -a."balance" END)
      - COALESCE(h.held, 0) < 0;

-- name: INV-G10 overdraft groups non-negative in sum
SELECT a."overdraft_group"
FROM "accounts" a
WHERE a."overdraft_group" IS NOT NULL
GROUP BY a."book_id", a."overdraft_group"
HAVING SUM(CASE WHEN a."kind" IN ('asset','expense') THEN a."balance" ELSE -a."balance" END) < 0;

-- name: INV-G11 amounts respect the currency's minor units
SELECT e."id"
FROM "entries" e JOIN "currencies" c ON c."code" = e."currency"
WHERE e."amount" <> ROUND(e."amount", c."minor_units");
-- variant sqlite:
--| SELECT e."id" FROM "entries" e JOIN "currencies" c ON c."code" = e."currency"
--| WHERE ABS(e."amount" - ROUND(e."amount", c."minor_units")) > 0.00005;

-- name: INV-G12 journal_id iff captured
SELECT "id" FROM "holds"
WHERE ("status" = 'captured' AND "journal_id" IS NULL)
   OR ("status" <> 'captured' AND "journal_id" IS NOT NULL);

-- name: INV-G13a snapshots equal the live sum at as_of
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

-- name: INV-G13b every closed period has its snapshots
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

-- name: INV-G13c no snapshot at an open period's end
SELECT s."account_id", s."as_of"
FROM "balance_snapshots" s
JOIN "accounts" a ON a."id" = s."account_id"
JOIN "periods" p ON p."book_id" = a."book_id" AND p."ends_on" = s."as_of"
WHERE p."status" = 'open';

-- name: INV-G14 reversals mirror the reversed journal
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

-- name: INV-G15 periods of a book do not overlap
SELECT p1."id", p2."id"
FROM "periods" p1
JOIN "periods" p2 ON p2."book_id" = p1."book_id" AND p1."id" < p2."id"
WHERE p1."starts_on" <= p2."ends_on" AND p2."starts_on" <= p1."ends_on";
