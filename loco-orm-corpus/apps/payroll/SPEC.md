# Corpus app: payroll — ORM-neutral specification

Unit SA, KPI 16 round (D958). Written from the loco-orm guide alone; expected values come from the recorded ActiveRecord run. Shared rules are in [`../CONVENTIONS.md`](../CONVENTIONS.md) ("CONVENTIONS section N").

## 1. Domain

Employees, fortnightly pay periods, timesheets, deductions, retro adjustments and payslips. `NOW` = `2026-03-01T12:00:00.000000Z`. **What it stresses:** decimal money with half-away-from-zero rounding, percentage deductions rounded per line, recursive CTEs (org tree, day series), a plain CTE joined back (top earner per department), window functions (rank, dense_rank, running sum, lag, named windows), row locking and an immediate transaction on period close, a 4-way concurrent close race, per-employee savepoints, and closed error labels.

## 2. Schema

Six tables owned by `apps/payroll/src/schema.rs`: `employees` (unique `code`, `manager_id` self FK, `hourly_rate` decimal(10,2) > 0), `pay_periods` (unique `label`, `open|closed`), `timesheets` (unique `(employee_id, worked_on)`, `hours` decimal(5,2) in 0..24), `deductions` (unique `(employee_id, code)`, kind `flat|pct`, `amount` decimal(10,4)), `adjustments` (retro `hours_delta`), `payslips` (unique `(employee_id, period_id)`, `net >= 0`).

## 3. Seed (`gen.rs`)

12 employees per scale unit across `eng|ops|sales|support`, managers form a ternary tree, employee 11 is inactive. Six periods: 1-2 closed with payslips, 3-6 open. Weekday timesheets with quarter-hour hours, some unapproved or missing. Deductions: health flat for all, pension 4.5% for even ids, union flat for `ops`, garnishment 7.25% for ids divisible by 5. Three retro adjustments applying in period 3.

## 4. Pay rules

Only approved hours count. Per day: 8 hours regular, the rest at 1.5x; retro hours are paid at the plain rate. Gross is rounded to cents; a flat deduction is taken as is, a percentage deduction is `round(gross * pct / 100, 2)` per line; net = gross - deductions. An employee with no hours and no retro gets no payslip. Money is computed in decimals in the application and rendered at fixed scale (CONVENTIONS section 2); SQL-side sums on SQLite carry the `[sqlite-decimal]` caveat.

## 5. Steps

Steps run in order on one database, so each mutating step owns a period.

| id | step |
|---|---|
| P01 | roster: headcount per department, inactive employees |
| P02 | preview period 3 pay for employees 1-8 |
| P03 | SQL `round(rate*1.15, 2)` for employees 1-8, total of all rates |
| P04 | close period 3, close it again (`already_closed`), retro employees' gross |
| P05 | four concurrent closers of period 4: one winner, three `already_closed` Cov: C.conc.8, E.race.double_claim |
| P06 | add timesheets: ok, duplicate, > 24h, unknown employee, closed period, unknown period Cov: E.violation.unique, E.violation.fk, E.violation.check |
| P07 | retro adjustments: closed source, negative, open source |
| P08 | recursive org CTE: headcount and period-2 net per depth Cov: S.tree.self_ref_50 |
| P09 | recursive day series left-joined to period-5 timesheets Cov: S.time.range |
| P10 | per-department rank, dense_rank, running net, lag (top two) |
| P11 | audit: recompute every payslip's deductions |
| P12 | year-to-date and change per period, named window, employees 1-3 |
| P13 | stray payslip then a failing close: `unique_violation`, rolled back, period stays open Cov: C.tx, C.tx.failed, E.violation.unique |
| P14 | close period 6 with per-employee savepoints; one `check_violation` skipped Cov: C.savepoint.d1, E.violation.check |
| P15 | top earner per department of period 2 via a CTE joined back |

Invariants: [`invariants.sql`](invariants.sql).
