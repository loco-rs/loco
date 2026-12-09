# Corpus app: library — ORM-neutral specification

Unit SA, maturity round (D956). Written from the loco-orm guide alone; expected values come from the recorded ActiveRecord run. All shared rules are in [`../CONVENTIONS.md`](../CONVENTIONS.md) ("CONVENTIONS section N").

## 1. Domain

An integrated library system: branches, patrons with cards, titles with authors and JSON subjects, physical copies, loans, reservation queues and overdue fines. `NOW` = `2026-03-01T12:00:00.000000Z`, `TODAY` = `2026-03-01`. **What it stresses:** a partial unique index as the last line of defence for "one open loan per copy", a composite-key link table, grouped counts through joins, a window-ranked queue, `HAVING`, decimal fines with a cap, date parts, a typed JSON column, `ILIKE`, preloading, upsert, bulk update through a subquery, and the closed error labels for CHECK, unique pair and foreign-key violations.

## 2. Schema

Nine tables (`branches`, `patrons`, `authors`, `titles`, `authorships` (PK `(title_id, author_id)`), `copies`, `loans`, `reservations`, `fines`); the schema is owned by the loco migration `apps/library/src/schema.rs`. `loans` has a partial unique index on `copy_id` where `returned_at IS NULL`; `fines.amount` has `CHECK (amount > 0)` and a unique `loan_id`; `patrons.status` is checked against `active|suspended|expired`; `reservations` is unique on `(title_id, patron_id)`.

## 3. Seed (`gen.rs`)

3 branches, 40 patrons (`P0001..P0040`; `status` suspended when `id%13=0`, expired when `id%13=7`; email NULL when `id%6=0`), 25 authors, 60 titles, 150 copies (`C-00001..`; lost when `id%47=0`, on_loan when `id%5=0`), returned loans with late fines at 0.25 a day capped at the copy price (unpaid ones summed into `patrons.fines`), one open loan per on-loan copy, and reservations for titles 3, 7, 12 and 20.

## 4. Steps

Rules: a failed unit of work leaves the database unchanged; fines are `min(days_late * 0.25, price)`; a loan lasts 21 days, a renewal adds 14.

| id | step |
|---|---|
| L01 | open loans per branch code |
| L02 | overdue open loans: total and the ten oldest (due date, id) |
| L03 | checkout `P0001`/`C-00002`, then a copy that is out, a suspended patron, an unknown card, and a raw second open loan (`unique_violation`) |
| L04 | check in the first overdue loan (fine and patron total), the first on-time loan, an already returned loan (`conflict`), an unknown loan (`not_found`) |
| L05 | renewals of the first six open loans: `overdue`, `limit` (2 renewals), `reserved` (pending reservation on the title) or `renewed` |
| L06 | the most requested title's pending queue with positions |
| L07 | top five titles with at least four loans |
| L08 | `P0003` with loans preloaded: loans, open, renewals |
| L09 | top eight authors with at least three titles |
| L10 | case-insensitive title search `%war%` ordered by (year, id) |
| L11 | delete a patron with history (`foreign_key_violation`), create and delete an idle one |
| L12 | pay every unpaid fine of the first patron who owes one; patron balance to zero |
| L13 | upsert patrons by card (rename one, insert one); `updated_at` is set to NOW explicitly on both sides |
| L14 | JSON subjects of titles 1..6 (SQL NULL prints `null`) |
| L15 | patrons by joining month |
| L16 | the first eight patrons by (email, id): the dialect's default NULL placement |
| L17 | CHECK on status, CHECK on fine amount, duplicate reservation, orphan loan: closed labels |
| L18 | average copy price per branch, two places |
| L19 | titles page 3 (7 per page) by (title, id), total, distinct languages |

Order rules: every list ends in a unique key. Invariants: [`invariants.sql`](invariants.sql).
