# Corpus app: clinic — ORM-neutral specification

Unit SA, maturity round (D956). Written from the loco-orm guide alone; expected values come from the recorded ActiveRecord run. All shared rules are in [`../CONVENTIONS.md`](../CONVENTIONS.md) ("CONVENTIONS section N").

## 1. Domain

A clinic schedule: providers, patients, recurring weekly availability slots, and appointments with overlap rules, cancellation and rescheduling. `NOW` = `2026-03-01T12:00:00.000000Z` (a Sunday). **What it stresses:** a partial unique index (`provider_id, starts_at` where `status <> 'cancelled'`) beside an application-level interval overlap check inside a transaction, time-window range filters on timestamps, date parts (`extract` month), `HAVING`, `NOT IN` a subquery, a bulk status sweep, upsert, a window-ranked list, free-slot expansion of recurring templates in application code, and closed error labels for CHECK, unique, foreign-key violations.

## 2. Schema

Four tables (`providers`, `patients` (unique `mrn`), `slots` (unique `(provider_id, weekday, start_min)`, `weekday` 0-6 Sunday first, minutes since midnight), `appointments`); the schema is owned by the loco migration `apps/clinic/src/schema.rs`. `appointments.status` is checked against `booked|completed|cancelled|no_show`; `ends_at > starts_at` is checked.

## 3. Seed (`gen.rs`)

5 providers (5 is inactive), 30 patients `M0001..M0030` (email NULL when `id%5=0`), templates Monday/Wednesday/Friday 09:00-12:00 for providers 1-4, Tuesday 13:00-16:00 for providers 2 and 4, Monday only for provider 5, and about half of all 30-minute visits from 2026-02-02 to 2026-03-20 booked (past ones completed, cancelled, no_show or stale `booked`; future ones booked or cancelled).

## 4. Steps

Rules: an appointment overlaps another of the same provider when `start < other.end AND end > other.start` and neither is cancelled; a booking must lie inside one recurring slot of its provider and weekday; a cancelled appointment records `cancelled_at`; a reschedule ignores the appointment itself.

| id | step |
|---|---|
| C01 | provider 1's 2026-03-04 schedule in time order |
| C02 | overlap counts for four windows that day Cov: S.time.range |
| C03 | bookings: ok, same start, half-overlap, inactive provider, Sunday, past slot end, unknown patient Cov: S.time.range, E.violation.fk, E.violation.check |
| C04 | cancel a booked visit, cancel again (`conflict`), unknown id, rebook the freed slot Cov: E.race.stale |
| C05 | duplicate live start, cancelled twin at the same start, reversed span, bad status, orphan patient Cov: E.violation.unique, E.violation.check, E.violation.fk |
| C06 | appointments per status Cov: S.enum.values |
| C07 | providers with at least ten kept visits, busiest first |
| C08 | patients with no appointment (`NOT IN`) Cov: S.in.null_member, S.null.in_predicate |
| C09 | sweep past `booked` to `no_show`: swept, left, total Cov: S.time.precision, S.bulk.sizes |
| C10 | free 30-minute starts for five provider-days Cov: S.time.range |
| C11 | live appointments per month of the start Cov: S.time.range |
| C12 | upsert patients by `mrn` (`updated_at` set explicitly) Cov: S.str.case, E.race.unique |
| C13 | provider 1's next five live visits with a position Cov: S.sort.ties |
| C14 | reschedule: to a free slot, a 15-minute shift into a neighbour, onto a taken start, unknown id Cov: E.violation.unique |
| C15 | free slots per weekday of one week, providers 2 and 4 Cov: S.time.dst, S.time.range |
| C16 | delete a patient with visits, an idle patient, a provider with slots Cov: E.violation.fk |

Order rules: every list ends in a unique key or a total order. SQLite timestamp text: the Ruby side prepends the booking app's six-digit-fraction shim. Invariants: [`invariants.sql`](invariants.sql).
