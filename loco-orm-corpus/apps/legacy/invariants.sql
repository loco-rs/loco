-- Corpus app: legacy. Invariants from SPEC.md §4.
-- Every query must return zero rows at any quiescent point.
-- Portability: identifiers are double-quoted (ANSI). On MySQL run with
--   SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES');
-- Each query is preceded by "-- name: <id>". A block starting with
-- "-- variant <dialect>:" right after a query replaces it on that dialect;
-- the variant's SQL is on the following lines prefixed by "--| ".
-- Every name is quoted because the schema is made of reserved words and mixed case.

-- name: INV-L01 order total = sum of line EXT
SELECT o."order_no"
FROM "order" o
LEFT JOIN (
  SELECT "order_no", SUM("EXT") AS s FROM "ORDLINE" GROUP BY "order_no"
) l ON l."order_no" = o."order_no"
WHERE o."total" <> COALESCE(l.s, 0);

-- name: INV-L02 EXT = round(QTY * PRICE, 2), half away from zero
SELECT "order_no", "LINE_NO" FROM "ORDLINE"
WHERE "EXT" <> ROUND("QTY" * "PRICE", 2);
-- variant sqlite:
--| SELECT "order_no", "LINE_NO" FROM "ORDLINE"
--| WHERE ABS("EXT" - ROUND("QTY" * "PRICE", 2)) > 0.006;
-- [D] SQLite evaluates the product in binary floating point, so half-way cases
-- cannot be checked exactly there; only gross errors are caught on SQLite.

-- name: INV-L03 NEXTNUM('ORDER') above every order number
SELECT n."key"
FROM "NEXTNUM" n
WHERE n."key" = 'ORDER'
  AND n."value" <= (SELECT COALESCE(MAX("order_no"), 0) FROM "order");

-- name: INV-L04a order notes name existing orders
SELECT x."NOTE_KEY", x."SEQ"
FROM "NOTES" x
WHERE x."NOTE_TYPE" = 'O'
  AND NOT EXISTS (
    SELECT 1 FROM "order" o
    WHERE CAST(o."order_no" AS VARCHAR(20)) = x."NOTE_KEY");
-- variant mysql:
--| SELECT x."NOTE_KEY", x."SEQ" FROM "NOTES" x
--| WHERE x."NOTE_TYPE" = 'O'
--|   AND NOT EXISTS (SELECT 1 FROM "order" o
--|                   WHERE CAST(o."order_no" AS CHAR) = x."NOTE_KEY");

-- name: INV-L04b customer notes name existing customers (trimmed key)
SELECT x."NOTE_KEY", x."SEQ"
FROM "NOTES" x
WHERE x."NOTE_TYPE" = 'C'
  AND NOT EXISTS (
    SELECT 1 FROM "CUSTMAST" c WHERE RTRIM(c."CUSTNO") = x."NOTE_KEY");

-- name: INV-L04c item notes name existing items
SELECT x."NOTE_KEY", x."SEQ"
FROM "NOTES" x
WHERE x."NOTE_TYPE" = 'I'
  AND NOT EXISTS (SELECT 1 FROM "ITEM" i WHERE i."ITEMNO" = x."NOTE_KEY");

-- name: INV-L05 note sequence numbers start at 1
SELECT "NOTE_TYPE", "NOTE_KEY", "SEQ" FROM "NOTES" WHERE "SEQ" < 1;

-- name: INV-L06a exactly one group root, and it is ALL
SELECT "code" FROM "group" WHERE "parent" IS NULL AND "code" <> 'ALL'
UNION ALL
SELECT 'missing-root' FROM (SELECT 1 AS "one") d
WHERE NOT EXISTS (SELECT 1 FROM "group" WHERE "code" = 'ALL' AND "parent" IS NULL);

-- name: INV-L06b group tree acyclic within 10 levels
WITH RECURSIVE walk ("start", "cur", "depth") AS (
  SELECT g."code", g."parent", 1 FROM "group" g WHERE g."parent" IS NOT NULL
  UNION ALL
  SELECT w."start", g."parent", w."depth" + 1
  FROM walk w JOIN "group" g ON g."code" = w."cur"
  WHERE g."parent" IS NOT NULL AND w."depth" <= 10 AND w."cur" <> w."start"
)
SELECT DISTINCT "start" FROM walk WHERE "cur" = "start" OR "depth" > 10;

-- name: INV-L07 rep tree acyclic within 10 levels
WITH RECURSIVE walk ("start", "cur", "depth") AS (
  SELECT r."RepCode", r."Manager", 1 FROM "SalesRep" r WHERE r."Manager" IS NOT NULL
  UNION ALL
  SELECT w."start", r."Manager", w."depth" + 1
  FROM walk w JOIN "SalesRep" r ON r."RepCode" = w."cur"
  WHERE r."Manager" IS NOT NULL AND w."depth" <= 10 AND w."cur" <> w."start"
)
SELECT DISTINCT "start" FROM walk WHERE "cur" = "start" OR "depth" > 10;

-- name: INV-L08 line quantity sign matches order type
SELECT l."order_no", l."LINE_NO"
FROM "ORDLINE" l JOIN "order" o ON o."order_no" = l."order_no"
WHERE (o."type" = 'R' AND l."QTY" > 0)
   OR (o."type" IN ('S','Q') AND l."QTY" < 0);

-- name: INV-L09 held customers have no open orders
SELECT o."order_no"
FROM "order" o JOIN "CUSTMAST" c ON c."CUSTNO" = o."CustNo"
WHERE c."STATUS" = 'H' AND o."status" = 'OP';

-- name: INV-L10 stock never negative
SELECT "ITEMNO", "WHSE", "BIN" FROM "WHSE_STOCK" WHERE "QTY" < 0;

-- name: INV-L11 Y/N flags
SELECT 'CUSTMAST' AS t, "CUSTNO" AS k FROM "CUSTMAST" WHERE "TAXEXEMPT" NOT IN ('Y','N')
UNION ALL
SELECT 'ITEM', "ITEMNO" FROM "ITEM" WHERE "ACTIVE" NOT IN ('Y','N')
UNION ALL
SELECT 'SalesRep', "RepCode" FROM "SalesRep" WHERE "Active" NOT IN ('Y','N');

-- name: INV-L12 TS_TIME is a valid HHMMSS
SELECT "TS_DATE", "TS_TIME", "TABLE_NAME", "KEYVAL" FROM "AUDITLOG"
WHERE LENGTH("TS_TIME") <> 6
   OR SUBSTR("TS_TIME",1,1) NOT BETWEEN '0' AND '9'
   OR SUBSTR("TS_TIME",2,1) NOT BETWEEN '0' AND '9'
   OR SUBSTR("TS_TIME",3,1) NOT BETWEEN '0' AND '9'
   OR SUBSTR("TS_TIME",4,1) NOT BETWEEN '0' AND '9'
   OR SUBSTR("TS_TIME",5,1) NOT BETWEEN '0' AND '9'
   OR SUBSTR("TS_TIME",6,1) NOT BETWEEN '0' AND '9'
   OR SUBSTR("TS_TIME",1,2) > '23'
   OR SUBSTR("TS_TIME",3,2) > '59'
   OR SUBSTR("TS_TIME",5,2) > '59';

-- name: INV-L13 ShipDate set iff shipped/invoiced, and not before OrderDate
SELECT "order_no" FROM "order"
WHERE ("status" IN ('SH','IN') AND "ShipDate" IS NULL)
   OR ("status" NOT IN ('SH','IN') AND "ShipDate" IS NOT NULL)
   OR ("ShipDate" IS NOT NULL AND "ShipDate" < "OrderDate");
