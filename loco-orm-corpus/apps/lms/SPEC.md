# Corpus app: lms — ORM-neutral specification

KPI16 round. Written from the guide alone; shared rules are in [`../CONVENTIONS.md`](../CONVENTIONS.md). Expected values come from the recorded ActiveRecord run, never from this file.

Cov: upsert (update-all / set-expression / ignore), composite primary key, JSON column write and read, aggregates with FILTER, window functions (rank, dense_rank, row_number, partition_by), transaction commit and rollback, unique and foreign-key violation labels, recursive CTE (up, down, cycle-safe UNION).

`NOW` = `2026-03-01T12:00:00.000000Z`. Shape set: `base` (the seeded snapshot; steps run in id order on one database per side, so later steps see earlier writes).

## Domain
A learning platform. Courses hold ordered modules; users enrol (once per course); progress is one row per (enrollment, module) and is only ever upserted; quiz attempts store the submitted answers as JSON; finishing a course in a transaction creates a certificate. Courses form a prerequisite chain (intro → ownership → async → systems; sql → tuning).

## Schema
`users`, `courses` (self-referential `prerequisite_id`), `modules` (unique course+position), `enrollments` (unique user+course, status check), `module_progress` (primary key enrollment_id+module_id), `quiz_attempts` (json `answers`), `certificates` (unique enrollment, unique code).

## Steps
| id | what |
|---|---|
| L01 | catalogue: per-course module count and point sum, prerequisite slug Cov: S.rel.fanout |
| L02 | enrol: new, duplicate (unique_violation), unknown user (foreign_key_violation) Cov: E.violation.unique, E.violation.fk |
| L03 | upsert, update all columns Cov: S.bulk.dup_in_batch |
| L04 | upsert, `attempts = attempts + excluded.attempts` Cov: S.bulk.dup_in_batch |
| L05 | upsert, ignore on conflict Cov: S.bulk.dup_in_batch |
| L06 | quiz attempts with JSON answers, graded in the app; best score per (enrollment, module) Cov: S.json.structure |
| L07 | leaderboard: sum, rank, dense_rank over the sum Cov: S.sort.ties |
| L08 | top two per module: row_number over partition Cov: S.sort.ties |
| L09 | complete enrollments in a transaction (incomplete / completed / already) Cov: C.tx |
| L10 | certificate unique violation rolls the enrollment update back Cov: C.tx, C.tx.failed, E.violation.unique |
| L11 | prerequisite ancestors and descendants (recursive CTE) Cov: S.tree.self_ref_50 |
| L12 | missing prerequisites per user Cov: S.rel.fanout |
| L13 | introduce a cycle, walk it with UNION Cov: S.tree.self_ref_50 |
| L14 | completion stats per course (count FILTER) Cov: S.rel.fanout |

`invariants.sql`: lms.inv01 (certificate only for a completed enrollment), lms.inv02 (points within max_points).
