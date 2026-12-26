-- uuid invariants. Each query returns zero rows at any quiescent point.

-- @id uuid.inv01
-- @dialects postgres,sqlite
-- @desc every post belongs to an existing account
SELECT p."id" FROM "posts" p
WHERE NOT EXISTS (SELECT 1 FROM "accounts" a WHERE a."id" = p."account_id");
