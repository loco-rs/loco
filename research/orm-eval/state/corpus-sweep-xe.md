# Corpus differential sweep XE (D1836)

Base eb4004d06, toolchain bootstrap, AR gems via the research/orm-eval/activerecord Gemfile, `psycopg[binary]` installed for the PG tier.
Each app: `cargo build -q -p loco-orm-corpus --bin <app>`, then `corpus_diff.py <app>` (SQLite) and `--pg postgres://orm:orm@localhost/orm_test`.

| app | sqlite diffs before/after | pg diffs before/after | root causes | fixes |
|---|---|---|---|---|
| analytics | 0/0 (49 steps) | 0/0 | none | none |
| auction | 0/0 (13) | 0/0 | none | none |
| auditlog | 0/0 (14) | harness error, then 0/0 (14) | the running PG server was stale: loading plpgsql.so failed ("undefined symbol heap_datum_update_type") in CREATE FUNCTION. Environment fault, not a Loco/AR divergence. | `pg_ctlcluster 16 main restart` |
| billing | 0/0 (31) | 0/0 | none | none |
| booking | 0/0 (45) | 0/0 | none | none |
| clinic | 0/0 (16) | 0/0 | none | none |
| cms | 0/0 (45) | 0/0 | none | none |
| commerce | 0/0 (43) | 0/0 (45) | the 2 extra PG steps are pg_only steps | none |
| conference | 0/0 (10) | 0/0 | none | none |
| fleet | 0/0 (12) | 0/0 | none | none |
| inventory | 0/0 (24) | 0/0 | none | none |
| jobs | 0/0 (44) | 0/0 | none | none |
| ledger | 0/0 (43) | 0/0 (51) | the 8 extra PG steps are pg_only steps | none |
| legacy | 0/0 (43) | 0/0 | none | none |
| library | 0/0 (21) | 0/0 | none | none |
| listings | 0/0 (14) | 0/0 | none | none |
| lms | 0/0 (14) | 0/0 | none | none |
| logistics | 0/0 (10) | 0/0 | none | none |
| medrecords | 0/0 (10) | 0/0 | none | none |
| messaging | 0/0 (43) | 0/0 | none | none |

Result: 20 apps, 0 differences on both dialects. No Loco divergence found, so no loco-orm change and no xe_*.rs regression test was needed. No RACY/mask entries added.

## Raw diff lines (corpus_diff.py output, base eb4004d06)

```
sqlite analytics: 49 steps, 0 differences
pg     analytics: 49 steps, 0 differences
sqlite auction: 13 steps, 0 differences
pg     auction: 13 steps, 0 differences
sqlite auditlog: 14 steps, 0 differences
pg     auditlog: 14 steps, 0 differences
sqlite billing: 31 steps, 0 differences
pg     billing: 31 steps, 0 differences
sqlite booking: 45 steps, 0 differences
pg     booking: 45 steps, 0 differences
sqlite clinic: 16 steps, 0 differences
pg     clinic: 16 steps, 0 differences
sqlite cms: 45 steps, 0 differences
pg     cms: 45 steps, 0 differences
sqlite commerce: 43 steps, 0 differences
pg     commerce: 45 steps, 0 differences
sqlite conference: 10 steps, 0 differences
pg     conference: 10 steps, 0 differences
sqlite fleet: 12 steps, 0 differences
pg     fleet: 12 steps, 0 differences
sqlite inventory: 24 steps, 0 differences
pg     inventory: 24 steps, 0 differences
sqlite jobs: 44 steps, 0 differences
pg     jobs: 44 steps, 0 differences
sqlite ledger: 43 steps, 0 differences
pg     ledger: 51 steps, 0 differences
sqlite legacy: 43 steps, 0 differences
pg     legacy: 43 steps, 0 differences
sqlite library: 21 steps, 0 differences
pg     library: 21 steps, 0 differences
sqlite listings: 14 steps, 0 differences
pg     listings: 14 steps, 0 differences
sqlite lms: 14 steps, 0 differences
pg     lms: 14 steps, 0 differences
sqlite logistics: 10 steps, 0 differences
pg     logistics: 10 steps, 0 differences
sqlite medrecords: 10 steps, 0 differences
pg     medrecords: 10 steps, 0 differences
sqlite messaging: 43 steps, 0 differences
pg     messaging: 43 steps, 0 differences
```

auditlog pg line is from the rerun after the PG server restart (first attempt failed on plpgsql.so).

## New apps (D1836, D1854)

| app | steps | sqlite diffs | pg diffs | what it covers | Loco fixes |
|---|---|---|---|---|---|
| franchise | 18 | 0 | 0 | composite PKs and FKs, query_constraints, has_many through a composite link, touch, insert_many / upsert_many | none; AR 8.1.4.1 raises on counter_cache over a composite FK and on `where(pk => [])`, left out |
| catalog | 18 | 0 | 0 | STI 3 levels, polymorphic belongs_to / has_many as / through source_type, counters and touch chains | `sti(.., base = B)` so a subtype can declare `has_many(as = ..)` (xe_sti_morph_has_many) |
| workflow | 18 | 0 | 0 | enums, lock_version, nested attributes, callback order, transactions, savepoints | nested entries honour `autosave(rel)`; `chain.dependents()`; destroy queues commit callbacks parent-first (xe_callback_order) |
| migrations | 16 | open | open | 15 migrations + a redo, schema read back with shared SQL | see the migrations findings below |

### migrations findings (D1854), not yet fixed

Indexes (names and definitions), foreign key actions, change_column / default / null effects, rename_column and rename_table
index renames, the redo of a reverted migration: all equal to ActiveRecord on PostgreSQL. What differs:

1. Constraint names. Loco prefixes a given check name (`ck_posts_posts_views_nonneg`, Rails keeps `posts_views_nonneg`) and
   names foreign keys `fk_<table>_<column>` where Rails 8.1 names them `fk_rails_<first 10 hex of sha256("<table>_<column>_fk")>`.
   Bugs for any app that moves between the two (`remove_check_constraint name:` of a Rails-made database).
2. PostgreSQL types: `bigint` primary key is an identity (Rails: `bigserial`, default `nextval(..)`), `timestamps` are
   `timestamptz` (Rails `timestamp`), `json` is `jsonb`, `float` is `real` (Rails `double precision`), a decimal default `0` (Rails `0.0`).
3. SQLite DDL: `loco_len_*` / `loco_range_*` CHECKs on every sized or integer column, `real` for `float`, `decimal(10, 2)`
   spacing, default literals `1` / `0` for `TRUE` / `0.0`, `bigint` for a reference column where Rails writes `integer`.
Items 2 and 3 are design decisions older than this unit; item 1 is a plain divergence.

## findcreate (D1893)

findcreate: 16 steps, 0 differences (SQLite and PostgreSQL). One Loco divergence fixed: `create_or_find_by` / `find_or_create_by` read the row back
after a failed `unique` validation, where Rails returns the invalid record (`xe_find_create.rs`, guide §547). `Select::exactly_one` added.

## attrassign (D1915)

attrassign: 14 steps, 0 differences (SQLite and PostgreSQL). Fixed: MissingAttributeError message (Rails wording), the key as a nil attribute on a
partial record, `Partial::read` / `Partial::present` (`xe_partial_attrs.rs`, guide §548). Stringly assignment forms recorded as not representable in D1915.

## throughx (D1929)

throughx: 14 steps, 0 differences (SQLite and PostgreSQL). Fixed: source_type test in the through join's ON (where.missing over it), create through a scoped
relation, one DELETE for delete/clear of join rows (`xe_through.rs`). See D1929.

## datetimex (D2402)

datetimex: 7 steps, 0 differences (SQLite and PostgreSQL). No Loco change needed; corpus_diff reads PostgreSQL infinity dates.
