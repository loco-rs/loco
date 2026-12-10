-- payroll invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10.

-- @id payroll.inv01
-- @dialects all
-- @desc a payslip's net equals gross minus deducted, to the cent
SELECT "id" FROM "payslips" WHERE ROUND("net" - ("gross" - "deducted"), 2) <> 0;

-- @id payroll.inv02
-- @dialects all
-- @desc a period is closed iff it records when it closed
SELECT "id" FROM "pay_periods" WHERE ("status" = 'closed') <> ("closed_at" IS NOT NULL);

-- @id payroll.inv03
-- @dialects all
-- @desc an employee has at most one payslip per period
SELECT "employee_id", "period_id" FROM "payslips"
GROUP BY "employee_id", "period_id" HAVING COUNT(*) > 1;

-- @id payroll.inv04
-- @dialects all
-- @desc a timesheet's day lies inside its period
SELECT t."id" FROM "timesheets" t JOIN "pay_periods" p ON p."id" = t."period_id"
WHERE t."worked_on" < p."starts_on" OR t."worked_on" > p."ends_on";

-- @id payroll.inv05
-- @dialects all
-- @desc a retro adjustment applies in a later period than its source
SELECT a."id" FROM "adjustments" a
JOIN "pay_periods" s ON s."id" = a."source_period_id"
JOIN "pay_periods" t ON t."id" = a."apply_period_id"
WHERE t."starts_on" <= s."ends_on";
