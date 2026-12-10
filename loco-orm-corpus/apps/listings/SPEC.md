# Corpus app: listings — ORM-neutral specification

KPI16 round. Written from the guide alone; shared rules are in [`../CONVENTIONS.md`](../CONVENTIONS.md). Expected values come from the recorded ActiveRecord run, never from this file.

Cov: PostgreSQL range type (tstzrange) with `&&`, `@>` on a value, `-|-`, `<@`, `<<`, exclusion constraint (GiST, with btree_gist) and its violation, point and box columns with `@>` on a point, `<@`, `&&` and the `<->` distance, price history with `lag` over a partition, jsonb saved searches (path reads portable, `@>` PostgreSQL only), filters with ordering, limit/offset and a count, group aggregates, a transaction that writes two tables.

`NOW` = `2026-04-01T12:00:00.000000Z`. Shape set: `base` (the seeded snapshot; steps run in id order on one database per side, so later steps see earlier writes).

## Domain
A real-estate site. Agents list properties in three cities; every price change is kept in a history; a visitor can save a search (its criteria are a JSON document) and run it later. On PostgreSQL a listing can also be booked for viewings over time ranges that must not overlap, and carries a point and a neighbourhood box. SQLite has no range or geometric types: those steps print `{"n_a":"sqlite"}` and the PG-only tables do not exist there; `@>` on a JSON document prints `{"error":"unsupported"}`.

## Schema
`agents`, `listings` (status check, index city+price), `price_history`, `saved_searches` (json `criteria`, unique owner+name). PostgreSQL only: `availabilities` (`period tstzrange`, exclusion constraint `listing_id WITH =, period WITH &&`), `listing_geo` (`loc point`, `area box`).

## Steps
| id | what |
|---|---|
| R01 | city stats over active listings (count, sum, min, max) |
| R02 | search: city, beds, price cap, ordered by price, a page, and the unpaged total |
| R03 | latitude/longitude bounding box |
| R04 | reprice in a transaction with its history row; a sold listing is refused (`conflict`) |
| R05 | price drops: `lag` of the price per listing |
| R06 | save a search (jsonb), a duplicate name (unique_violation), read back |
| R07 | run every saved search: the criteria become filters |
| R08 | search the criteria: text and number at a path, jsonb contains (PG) |
| R09 | PG: insert availability ranges, back-to-back ranges accepted |
| R10 | PG: `&&` against a requested stay; the listings still free |
| R11 | PG: an overlapping range violates the exclusion constraint (`conflict`), an adjacent one does not |
| R12 | PG: range operators (value in range, adjacent, contained, strictly left) |
| R13 | PG: geo: area contains a point, point in a viewport box, overlapping box, nearest three |
| R14 | final tallies |

`invariants.sql`: listings.inv01 (a price history row only for an existing listing's positive price), listings.inv02 (sold or withdrawn listings keep a positive price), listings.inv03 (PG: no overlapping availabilities for one listing).
