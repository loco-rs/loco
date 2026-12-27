# T1f shard 3 of 3 — re-judge by asserted behaviour (D66)

Rows reviewed: 351 (list: scratchpad `t1f_3.txt`). Rows changed: 151. Each changed row carries `t1f:was:<old>`. `counts.toml` untouched; `manifest.py lint` passes.

## Old -> new status counts (the 351 rows)

| status | before | after |
|---|---|---|
| port | 4 | 129 |
| deferred | 309 | 199 |
| na | 37 | 21 |
| compile-fail | 1 | 2 |

Main flows: deferred -> port 122 (setup or observation was the only blocker: collection writes as setup, query counters, association scopes, batches with limit or key filter, change_table/references index checks via harness, update_all with order+limit); na -> port 5; na -> deferred 15 (real features wrongly na: database-tasks, schema-dump, explain, callback-chain); deferred -> compile-fail 1 (out-of-range bind); port -> compile-fail 1 (insert into a view).

## Rows I am unsure about

- 11, 14: association limit / `limit(nil)` override.
- 27-29, 157-159: dependent on through; touch count asserts.
- 46: create_without_loading with count 3.
- 91, 92, 96-98: preload grouping, kept deferred.
- 107: `include?` with exists query.
- 129, 130: deferrable DDL (PG only).
- 138: dialect-specific error.
- 179, 335: Arel node subject (R12) versus typed spelling (T2b said port); kept R12.
- 64: private-helper row, na(R12) versus T2b na(R09).
- 220: composite-key keyset in `batches`; ported.
- 229-233: `where.missing` merged with a scope; merge is the subject, kept deferred.
- 261: advisory-lock release failure mid-block; kept na(R07).
- 304: sanitized order with array binds (R03 subject); kept.
- 319: reverted changes via `Changes::is_empty`/`changed`; kept port though T2b says dirty-tracking.
- 327: from-subquery ported via `#[cte]` (SPEC §4.11); 302 likewise.
- 334: left joins of two scoped associations; ported.
- 347: out-of-range bind set to compile-fail (D66.4); statement-cache is only the instrument.
