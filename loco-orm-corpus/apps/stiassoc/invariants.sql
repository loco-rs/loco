-- stiassoc invariants. Each query returns zero rows at any quiescent point.

-- @id stiassoc.inv01
-- @dialects postgres,sqlite
-- @desc a toy owner is stored under the STI base class name
SELECT "id" FROM "toys" WHERE "owner_type" <> 'Animal';
