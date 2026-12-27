# Corpus app: observatory — ORM-neutral specification

Unit EA. Shared rules are in [`../CONVENTIONS.md`](../CONVENTIONS.md). Expected values come from the recorded ActiveRecord run, never from this file.

Cov: time-series readings with a decimal value and a JSON note; PostgreSQL `tstzrange` observation windows; `numrange` reading bands whose upper bound is `infinity`; an empty range; range operators (`@>` on a value, `&&`, `-|-`, `<@`, `<<`, `isempty`); window functions over a range's lower bound (running `sum`, `lag`, `rank`); `hstore` labels with key/contains/any/all operators and a merge-and-drop edit; `jsonb` containment and `->>`; `point` and `box` with `<->` and `<@`; a BRIN index and the time-range scan it serves; group aggregates; a bulk insert; a `lag` delta.

`NOW` = `2026-06-01T12:00:00.000000Z`. Shape set: `base` (the seeded snapshot; steps run in id order on one database per side, so later steps see earlier writes).

## Domain
An environmental monitoring network. Stations (three air, one water) report hourly readings. Over the readings an operator defines six-hour observation windows, each with a reading band (a numeric range that may run to infinity), tags each station with free-form labels, structured attributes and a map position. SQLite has no range, hstore or geometric type: those steps print `{"n_a":"sqlite"}` and the PG-only tables (`windows`, `station_tags`) and the BRIN index do not exist there.

## Schema
`stations` (unique code), `samples` (decimal(12,3) `value`, json `meta`, unique station+metric+taken_at). PostgreSQL only: `windows` (`span tstzrange`, `band numrange`, `n`, `total`), `station_tags` (`labels hstore`, `attrs jsonb`, `loc point`), BRIN index on `samples.taken_at`.

## Seed
Stations 1 to 3 have 48 hourly `pm25` samples ending at `NOW`; station 4 has none (O01 adds its `ph` samples).

## Steps
| id | what |
|---|---|
| O01 | bulk insert 24 hourly pH samples for station 4; count, sum, min, max Cov: S.bulk.sizes |
| O02 | `lag` delta between consecutive pm25 samples of station 1 (first six) |
| O03 | PG: eight six-hour windows with bands `[0,12)`, `[12,35)`, `[35,infinity)` in turn, and one empty window Cov: S.time.range |
| O04 | PG: count and sum the samples inside each window and store them on it |
| O05 | PG: running sum, previous count and rank over windows, ordered by the span's lower bound Cov: S.time.range |
| O06 | PG: range operators on the span: holds an instant, overlaps, adjacent, contained, strictly left, empty Cov: S.time.range |
| O07 | PG: bands holding a value, including the excluded upper bound and a value far above any finite band |
| O08 | PG: tag three stations (hstore, jsonb, point) and read them back Cov: S.json.structure, S.array.edge |
| O09 | PG: hstore has-key, value, contains, any-key, all-keys; edit one station's labels (merge, drop) |
| O10 | PG: jsonb contains and `->>` Cov: S.json.structure |
| O11 | PG: nearest two stations to a point; stations inside a box |
| O12 | PG: the access method of the `taken_at` index (`brin`); per-station count and sum over a time range Cov: S.time.range |
| O13 | final tallies |

`invariants.sql`: observatory.inv01 (every sample belongs to a station and carries a non-negative value).
