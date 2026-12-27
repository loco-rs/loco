-- bulkwrites invariants. Each query returns zero rows at any quiescent point.

-- @id bulkwrites.inv01
-- @dialects postgres,sqlite
-- @desc every order has an account
SELECT o."id" FROM "orders" o WHERE NOT EXISTS (SELECT 1 FROM "accounts" a WHERE a."id" = o."account_id");
