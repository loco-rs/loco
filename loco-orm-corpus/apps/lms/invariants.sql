-- lms invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id lms.inv01
-- @dialects all
-- @desc a certificate exists only for a completed enrollment
SELECT "c"."id" FROM "certificates" "c"
JOIN "enrollments" "e" ON "e"."id" = "c"."enrollment_id"
WHERE "e"."status" <> 'completed';

-- @id lms.inv02
-- @dialects all
-- @desc progress never exceeds the module's max points
SELECT "p"."enrollment_id", "p"."module_id" FROM "module_progress" "p"
JOIN "modules" "m" ON "m"."id" = "p"."module_id"
WHERE "p"."points" > "m"."max_points";
