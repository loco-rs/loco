# library — lending-library workload (KPI 16 maturity round)

Written from the Loco ORM guide alone (basics, associations, migrations, querying); the only
code read besides the guide was the corpus conventions. Domain not in the corpus before:
branches, authors, books, composite-key authorships, copies, members, loans, holds.

Tables: branches, authors, books (counters + `lock_version`), authorships (PK `(book_id,
author_id)`), copies (status check), members (decimal balance, `lock_version`), loans (decimal
fine, nullable `returned_at`), holds (`unique(book_id, member_id)`). Fixed NOW 2026-03-01 12:00Z.

| step | covers |
|---|---|
| L01 | read all, in-memory sort, nullable date Cov: S.null.heavy |
| L02 | join via `belongs_to`, group_by + having + count, two-key order |
| L03 | join, `is_null`, date compare, typed tuple select |
| L04 | `nulls_last` ordering Cov: S.sort.nulls |
| L05 | sum / maximum / count_distinct / filtered sum on decimals Cov: S.dec.precision |
| L06 | composite-key `find`, hit and `not_found` Cov: S.key.composite2 |
| L07 | transaction: limit check, status change, create, expression counter (`update_all`) Cov: C.tx |
| L08 | decimal fine arithmetic, `update_all` with column expression, version bump |
| L09 | unique violation on `(book, member)`, delete_all, re-create Cov: E.violation.unique |
| L10 | optimistic lock `stale` Cov: E.race.stale |
| L11 | upsert: `update(col)`, `update_all_columns`, `ignore` Cov: S.bulk.dup_in_batch |
| L12 | FK violation on delete, unfiltered `delete_all` refused, bulk `update_all` Cov: E.violation.fk |
| L13 | LIKE with escaped `%`/`_`, unicode, byte order of names Cov: S.str.like_meta, S.uni.normalization |
| L14 | `find_in_batches` Cov: S.page.boundaries |
| L15 | eager load (`with`) |
| L16 | `any(..)` relation predicates, `exists` |
| L17 | `avg_decimal`, `minimum` on a date |
| L18 | offset/limit with `desc().nulls_first()` Cov: S.page.boundaries, S.sort.nulls |
| L19 | rollback on error inside a transaction Cov: C.tx.failed |
| L20 | `ilike` ASCII and non-ASCII Cov: S.str.case, S.uni.normalization |
| L21 | `select(col).distinct()` Cov: S.dup.values |

Ordering is total everywhere (explicit order_by). Run: `python3 scripts/corpus_diff.py library
[--pg ADMIN_URL]`.
