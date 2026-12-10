# newsdesk — multi-schema news desk (collation, generated columns, typed error classes)

Companion to `newsroom` (which owns full-text/revisions/scheduling). The name `newsroom` was
already taken (D678/D679), so this app covers what it does not: PostgreSQL schema-qualified
tables, collation-sensitive ordering, generated-column reads, deadlock and `statement_timeout`.

Tables: `desks`, `stories` (`priority` check 0..9, generated `title_len = LENGTH(title)` and
`headline = UPPER(title)`, both mapped `#[column(generated)]`). PostgreSQL only, in
`s.on(Dialect::Postgres, ..)`: generated `stories.search_vector` tsvector (+ GIN), schemas
`editorial` (`bylines`) and `archive` (`stories`, a second table named like the public one).
Fixed NOW 2026-03-01 12:00Z; no DB clock.

| step | covers |
|---|---|
| D01 | default vs `collate(Binary)` order (same-dialect comparison with ActiveRecord) |
| D02 | case-insensitive order/match: `NOCASE` on SQLite, `lower()` on PG |
| D03 | generated columns read after seed, create, `update_all`, delete |
| D04 | search: PG typed `websearch_to_tsquery` + rank; SQLite `ilike` fallback |
| D05 | unique / fk / not-null / check classes via `Error::label()` |
| D06 | PG deadlock: two transactions lock desks in opposite order -> `["committed","deadlock"]` |
| D07 | PG `TxOptions::statement_timeout` -> `statement_timeout`, not retryable, state intact |
| D08 | PG `editorial.bylines` insert/update/read (schema-qualified model) |
| D09 | PG move `public.stories` -> `archive.stories` in a transaction; second move `not_found` |
| D10 | `update_all` then grouped `count()`/`sum(title_len)` |

PG-only steps print `{"skipped":"postgres-only"}` on SQLite. `archive.stories.archived_at` is
`timestamp(6)` and maps to `NaiveDateTime` (`Timestamp` is timestamptz).

## Gaps

None. `NOCASE` is `Unsupported` on PG by design (D02 uses `lower()`).
