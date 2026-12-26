-- pgtypes invariants. Each query returns zero rows at any quiescent point.

-- @id pgtypes.inv01
-- @dialects postgres,sqlite
-- @desc device names are unique-ish: no empty names
SELECT "id" FROM "devices" WHERE "name" = '';
