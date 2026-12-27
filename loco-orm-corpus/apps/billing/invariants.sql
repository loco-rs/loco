-- billing invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.
-- Portability: identifiers are double-quoted (ANSI); Postgres and SQLite need nothing special.
-- [D] On SQLite, decimal columns have NUMERIC affinity and arithmetic runs in
-- binary floating point; sums are compared with a tolerance of 0.005 there.

-- @id billing.inv01
-- @dialects postgres
-- @desc items sum to the subtotal of every non-draft invoice
SELECT i."id" FROM "invoices" i
LEFT JOIN "invoice_items" x ON x."invoice_id" = i."id" AND x."tenant_id" = i."tenant_id"
WHERE i."status" <> 'draft'
GROUP BY i."id", i."subtotal"
HAVING COALESCE(SUM(x."amount"), 0) <> i."subtotal";

-- @id billing.inv01
-- @dialects sqlite
-- @desc items sum to the subtotal of every non-draft invoice
SELECT i."id" FROM "invoices" i
LEFT JOIN "invoice_items" x ON x."invoice_id" = i."id" AND x."tenant_id" = i."tenant_id"
WHERE i."status" <> 'draft'
GROUP BY i."id", i."subtotal"
HAVING ABS(COALESCE(SUM(x."amount"), 0) - i."subtotal") > 0.005;

-- @id billing.inv02
-- @dialects postgres
-- @desc total equals subtotal plus tax
SELECT "id" FROM "invoices" WHERE "total" <> "subtotal" + "tax";

-- @id billing.inv02
-- @dialects sqlite
-- @desc total equals subtotal plus tax
SELECT "id" FROM "invoices" WHERE ABS("total" - ("subtotal" + "tax")) > 0.005;

-- @id billing.inv03
-- @dialects postgres
-- @desc amount_paid equals the sum of the invoice payments
SELECT i."id" FROM "invoices" i
LEFT JOIN "payments" p ON p."invoice_id" = i."id"
GROUP BY i."id", i."amount_paid"
HAVING COALESCE(SUM(p."amount"), 0) <> i."amount_paid";

-- @id billing.inv03
-- @dialects sqlite
-- @desc amount_paid equals the sum of the invoice payments
SELECT i."id" FROM "invoices" i
LEFT JOIN "payments" p ON p."invoice_id" = i."id"
GROUP BY i."id", i."amount_paid"
HAVING ABS(COALESCE(SUM(p."amount"), 0) - i."amount_paid") > 0.005;

-- @id billing.inv04
-- @dialects all
-- @desc invoice items belong to the tenant of their invoice
SELECT x."id" FROM "invoice_items" x
JOIN "invoices" i ON i."id" = x."invoice_id"
WHERE i."tenant_id" <> x."tenant_id";

-- @id billing.inv05
-- @dialects all
-- @desc at most one non-canceled subscription per tenant
SELECT "tenant_id" FROM "subscriptions"
WHERE "status" <> 'canceled'
GROUP BY "tenant_id"
HAVING COUNT(*) > 1;
