-- legacy invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Portability: identifiers are double-quoted (ANSI). On MySQL run with
--   SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES');
-- Every name is quoted because the schema is made of reserved words and mixed case.

-- @id legacy.inv01
-- @dialects all
-- @desc order total = sum of line EXT
SELECT o."order_no"
FROM "order" o
LEFT JOIN (
  SELECT "order_no", SUM("EXT") AS s FROM "ORDLINE" GROUP BY "order_no"
) l ON l."order_no" = o."order_no"
WHERE o."total" <> COALESCE(l.s, 0);

-- @id legacy.inv02
-- @dialects postgres,mysql
-- @desc EXT = round(QTY * PRICE, 2), half away from zero
SELECT "order_no", "LINE_NO" FROM "ORDLINE"
WHERE "EXT" <> ROUND("QTY" * "PRICE", 2);

-- @id legacy.inv02
-- @dialects sqlite
-- @desc EXT = round(QTY * PRICE, 2), half away from zero
SELECT "order_no", "LINE_NO" FROM "ORDLINE"
WHERE ABS("EXT" - ROUND("QTY" * "PRICE", 2)) > 0.006;
-- [D] SQLite evaluates the product in binary floating point, so half-way cases
-- cannot be checked exactly there; only gross errors are caught on SQLite.

-- @id legacy.inv03
-- @dialects all
-- @desc NEXTNUM('ORDER') above every order number
SELECT n."key"
FROM "NEXTNUM" n
WHERE n."key" = 'ORDER'
  AND n."value" <= (SELECT COALESCE(MAX("order_no"), 0) FROM "order");

-- @id legacy.inv04a
-- @dialects postgres,sqlite
-- @desc order notes name existing orders
SELECT x."NOTE_KEY", x."SEQ"
FROM "NOTES" x
WHERE x."NOTE_TYPE" = 'O'
  AND NOT EXISTS (
    SELECT 1 FROM "order" o
    WHERE CAST(o."order_no" AS VARCHAR(20)) = x."NOTE_KEY");

-- @id legacy.inv04a
-- @dialects mysql
-- @desc order notes name existing orders
SELECT x."NOTE_KEY", x."SEQ" FROM "NOTES" x
WHERE x."NOTE_TYPE" = 'O'
  AND NOT EXISTS (SELECT 1 FROM "order" o
                  WHERE CAST(o."order_no" AS CHAR) = x."NOTE_KEY");

-- @id legacy.inv04b
-- @dialects all
-- @desc customer notes name existing customers (trimmed key)
SELECT x."NOTE_KEY", x."SEQ"
FROM "NOTES" x
WHERE x."NOTE_TYPE" = 'C'
  AND NOT EXISTS (
    SELECT 1 FROM "CUSTMAST" c WHERE RTRIM(c."CUSTNO") = x."NOTE_KEY");

-- @id legacy.inv04c
-- @dialects all
-- @desc item notes name existing items
SELECT x."NOTE_KEY", x."SEQ"
FROM "NOTES" x
WHERE x."NOTE_TYPE" = 'I'
  AND NOT EXISTS (SELECT 1 FROM "ITEM" i WHERE i."ITEMNO" = x."NOTE_KEY");

-- @id legacy.inv05
-- @dialects all
-- @desc note sequence numbers start at 1
SELECT "NOTE_TYPE", "NOTE_KEY", "SEQ" FROM "NOTES" WHERE "SEQ" < 1;

-- @id legacy.inv06a
-- @dialects all
-- @desc exactly one group root, and it is ALL
SELECT "code" FROM "group" WHERE "parent" IS NULL AND "code" <> 'ALL'
UNION ALL
SELECT 'missing-root' FROM (SELECT 1 AS "one") d
WHERE NOT EXISTS (SELECT 1 FROM "group" WHERE "code" = 'ALL' AND "parent" IS NULL);

-- @id legacy.inv06b
-- @dialects all
-- @desc group tree acyclic within 10 levels
WITH RECURSIVE walk ("start", "cur", "depth") AS (
  SELECT g."code", g."parent", 1 FROM "group" g WHERE g."parent" IS NOT NULL
  UNION ALL
  SELECT w."start", g."parent", w."depth" + 1
  FROM walk w JOIN "group" g ON g."code" = w."cur"
  WHERE g."parent" IS NOT NULL AND w."depth" <= 10 AND w."cur" <> w."start"
)
SELECT DISTINCT "start" FROM walk WHERE "cur" = "start" OR "depth" > 10;

-- @id legacy.inv07
-- @dialects all
-- @desc rep tree acyclic within 10 levels
WITH RECURSIVE walk ("start", "cur", "depth") AS (
  SELECT r."RepCode", r."Manager", 1 FROM "SalesRep" r WHERE r."Manager" IS NOT NULL
  UNION ALL
  SELECT w."start", r."Manager", w."depth" + 1
  FROM walk w JOIN "SalesRep" r ON r."RepCode" = w."cur"
  WHERE r."Manager" IS NOT NULL AND w."depth" <= 10 AND w."cur" <> w."start"
)
SELECT DISTINCT "start" FROM walk WHERE "cur" = "start" OR "depth" > 10;

-- @id legacy.inv08
-- @dialects all
-- @desc line quantity sign matches order type
SELECT l."order_no", l."LINE_NO"
FROM "ORDLINE" l JOIN "order" o ON o."order_no" = l."order_no"
WHERE (o."type" = 'R' AND l."QTY" > 0)
   OR (o."type" IN ('S','Q') AND l."QTY" < 0);

-- @id legacy.inv09
-- @dialects all
-- @desc held customers have no open orders
SELECT o."order_no"
FROM "order" o JOIN "CUSTMAST" c ON c."CUSTNO" = o."CustNo"
WHERE c."STATUS" = 'H' AND o."status" = 'OP';

-- @id legacy.inv10
-- @dialects all
-- @desc stock never negative
SELECT "ITEMNO", "WHSE", "BIN" FROM "WHSE_STOCK" WHERE "QTY" < 0;

-- @id legacy.inv11
-- @dialects all
-- @desc Y/N flags
SELECT 'CUSTMAST' AS t, "CUSTNO" AS k FROM "CUSTMAST" WHERE "TAXEXEMPT" NOT IN ('Y','N')
UNION ALL
SELECT 'ITEM', "ITEMNO" FROM "ITEM" WHERE "ACTIVE" NOT IN ('Y','N')
UNION ALL
SELECT 'SalesRep', "RepCode" FROM "SalesRep" WHERE "Active" NOT IN ('Y','N');

-- @id legacy.inv12
-- @dialects all
-- @desc TS_TIME is a valid HHMMSS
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

-- @id legacy.inv13
-- @dialects all
-- @desc ShipDate set iff shipped/invoiced, and not before OrderDate
SELECT "order_no" FROM "order"
WHERE ("status" IN ('SH','IN') AND "ShipDate" IS NULL)
   OR ("status" NOT IN ('SH','IN') AND "ShipDate" IS NOT NULL)
   OR ("ShipDate" IS NOT NULL AND "ShipDate" < "OrderDate");
