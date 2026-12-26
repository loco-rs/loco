# Corpus app: fleet — ORM-neutral specification

D1617 round (unit CO). Shared rules are in [`../CONVENTIONS.md`](../CONVENTIONS.md). Expected values come from the recorded ActiveRecord run, never from this file.

Cov: a vehicle-reservation workload. Portable: group aggregates, JSON path reads (`@>` PostgreSQL only), a reservation written in a transaction with a clash check, per-customer totals. PostgreSQL only: a tstzmultirange of open windows (containment, overlap, difference, range count, outer bounds), bookings under a GiST exclusion constraint whose violation is a typed error carrying the constraint name, range operators (`&&`, `@>`, `-|-`, `<@`, `<<`), a varchar array with `@>` and `&&`, a user-defined `floatrange` (`CREATE TYPE .. AS RANGE`) with value containment and a lower bound, and a jsonb attribute document.

`NOW` = `2026-04-01T12:00:00.000000Z`. Shape set: `base` (the seeded snapshot; steps run in id order on one database per side, so later steps see earlier writes).

## Domain
A rental fleet. Customers reserve vehicles for a period; a vehicle cannot be double-booked. On PostgreSQL each vehicle also publishes the windows in which it is open (a multirange), confirmed bookings are range-typed and guarded by an exclusion constraint, and a vehicle profile carries tags, a mileage band and free-form attributes. SQLite has no range, array or multirange types: those steps print `{"n_a":"sqlite"}` and the PG-only tables do not exist there; `@>` on a JSON document prints `{"error":"unsupported"}`.

## Schema
`customers` (tier check, unique name), `vehicles` (status check, index category+daily price; the class column is called `category`), `reservations` (status check, two foreign keys). PostgreSQL only: `vehicle_windows` (`open tstzmultirange`), `bookings` (`period tstzrange`, exclusion constraint `ex_bookings_overlap` on `vehicle_id WITH =, period WITH &&`, needs `btree_gist`), `vehicle_profiles` (`tags varchar[]`, `km_band floatrange`, `attrs jsonb`).

## Steps
| id | what |
|---|---|
| F01 | per-category stats over active vehicles (count, sum, min, max) |
| F02 | specs: text and number at a JSON path; jsonb contains (PG) Cov: S.json.structure |
| F03 | reserve in a transaction; a clash, a retired or serviced vehicle is refused (`conflict`) Cov: C.tx, E.violation.exclusion |
| F04 | totals per customer, cancelled reservations left out Cov: S.null.heavy |
| F05 | PG: open windows as multiranges; overlapping and adjacent members merge, read back Cov: S.array.edge |
| F06 | PG: which vehicles are open for a whole stay (`@>` a range), at an instant (`@>` a value), overlapping a period |
| F07 | PG: `difference` of multiranges, member count, outer lower/upper bound |
| F08 | PG: bookings; back-to-back accepted, an overlap violates the exclusion constraint (`conflict` + constraint name) Cov: E.violation.exclusion |
| F09 | PG: range operators on bookings; vehicles both open and unbooked for a stay |
| F10 | PG: profiles with a text array, a `floatrange` band and jsonb Cov: S.array.edge, S.json.structure |
| F11 | PG: array `@>`/`&&`, custom range `@>` value and lower bound, jsonb `@>` Cov: S.array.edge, S.json.structure |
| F12 | final tallies |

## Rules and quirks
- A generated id is printed only when it is the step's first insert into that table; otherwise natural keys (F03 prints no ids).
- ActiveRecord has no multirange, custom range or array operators: the Ruby side uses raw SQL (`sanitize_sql_array`). `varchar[] @> text[]` has no operator on PG, so the Ruby side casts the column (`tags::text[]`); the Loco renderer now does the same (see D1618).
- A column named `class` is rejected by ActiveRecord, hence `category`.
- ActiveRecord binds a `Time` in a raw SQLite `where` without fractional digits; the Ruby side formats it with `%6N` (`bind_time`).
- No manifest status is touched (D960).
