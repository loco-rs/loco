-- groupcalc invariants. Each query returns zero rows at any quiescent point.

-- @id groupcalc.inv01
-- @dialects postgres,sqlite
-- @desc every order has a customer
SELECT o."id" FROM "orders" o WHERE NOT EXISTS (SELECT 1 FROM "customers" c WHERE c."id" = o."customer_id");
