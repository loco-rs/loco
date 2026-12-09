# Maturity report, run `hp-d632-1` @ 9cbc465fc

Executed: 777 passed, 10 failed, 8 ignored. 22 tests carry tags; 749 passing tests carry none (their cells are not claimed). 0 tag patterns match no test in this log.

| Level | Applicable | Covered | Failing | Uncovered |
|---|---|---|---|---|
| 1-way | 303 | 31 | 0 | 272 |
| 2-way | 7650 | 77 | 0 | 7573 |
| 3-way F×D×S | 4140 | 0 | 0 | 4140 |

## Pairs

| Pair | Applicable | Covered | Failing |
|---|---|---|---|
| FD | 354 | 8 | 0 |
| FS | 2103 | 0 | 0 |
| FC | 1701 | 16 | 0 |
| FE | 512 | 9 | 0 |
| FA | 1540 | 0 | 0 |
| DS | 113 | 0 | 0 |
| DC | 38 | 9 | 0 |
| DE | 50 | 13 | 0 |
| DA | 24 | 0 | 0 |
| SC | 146 | 0 | 0 |
| SE | 162 | 0 | 0 |
| SA | 451 | 0 | 0 |
| CE | 331 | 22 | 0 |
| CA | 61 | 0 | 0 |
| EA | 64 | 0 | 0 |

## Excluded cells by reason (closed list, from applicability.toml)

- context-does-not-apply: 330
- dialect-lacks-feature: 11
- fault-not-injectable: 9
- independent-layers: 2261

## Work queue

`queue.tsv` lists every uncovered applicable cell. Uncovered 1-way values, by axis:

- **F** 8/177 covered; uncovered: agg.avg, agg.count, agg.count_distinct, agg.group_by, agg.having, agg.max, agg.min, agg.sum, batch.find_each, batch.in_batches, batch.stream, bulk.insert_many, bulk.upsert, bulk.upsert_many, conn.connect, conn.raw_execute, conn.raw_query, conn.replica_route, cte.with, cte.with_recursive, enumv.column, filter.and, filter.array_contains, filter.between, filter.column_cmp, filter.contains, filter.ends_with, filter.eq, filter.exists_subquery, filter.gt, filter.gte, filter.ilike, filter.in, filter.in_subquery, filter.is_not_null, filter.is_null, filter.json_path, filter.like, filter.lt, filter.lte, filter.ne, filter.not, filter.not_in, filter.not_like, filter.or, filter.raw, filter.starts_with, filter.tuple_in, find.by, find.by_key, find.create_or_find, find.exists, find.first, find.ids, find.last, find.many_by_keys, find.pluck, find.reload, find.sole, hook.after_commit, hook.after_write, hook.before_write, join.inner, join.left, join.relation, join.self, lock.for_share, lock.for_update, lock.nowait, lock.optimistic, lock.skip_locked, migrate.add_column, migrate.add_index, migrate.add_reference, migrate.create_enum, migrate.create_table, migrate.drop_enum, migrate.drop_table, migrate.raw_sql, migrate.remove_column, migrate.remove_index, migrate.remove_reference, migrate.rename_column, model.check_schema, order.by, order.by_expr, order.in_order_of, order.nulls, order.reverse, page.distinct, page.distinct_on, page.keyset, page.limit, page.offset, page.paginate, preload.count, preload.filtered, preload.nested, preload.with, rel.attach, rel.belongs_to, rel.counter_cache, rel.create_child, rel.dependent_delete, rel.dependent_nullify, rel.detach, rel.has_many, rel.has_many_through, rel.has_one, rel.has_one_through, rel.many_to_many, rel.poly_belongs_to, rel.poly_has_many, rel.poly_has_one, rel.self_ref, rel.touch, rel.where_has, runner.auto_invert, runner.down, runner.lock, runner.redo, runner.reset, runner.status, runner.up, select.columns, select.expr, select.none, select.scope, set.union, set.union_all, soft.delete, soft.force_delete, soft.only_deleted, soft.restore, soft.with_deleted, tx.savepoint, type.array, type.bool, type.bytes, type.date, type.datetime, type.decimal, type.enum, type.f32, type.f64, type.i16, type.i32, type.i64, type.id, type.json, type.option, type.string, type.text, type.time, type.uuid, valid.custom, valid.format, valid.length, valid.numericality, valid.presence, valid.uniqueness, window.over, write.create, write.delete, write.delete_all, write.timestamps, write.touch, write.update, write.update_all
- **D** 1/2 covered; uncovered: sqlite
- **S** 0/57 covered; uncovered: array.edge, blob.edge, bool.repr, bulk.dup_in_batch, bulk.sizes, col.db_default, ddl.populated, dec.precision, dup.values, enum.values, float.special, ident.odd, ident.reserved, in.empty, in.null_member, in.over_bind_limit, in.single, int.bounds, int.overflow, json.null, json.structure, key.composite2, key.composite3, key.integer, key.none, key.string, key.uuid, null.all, null.heavy, null.in_predicate, page.boundaries, rel.fanout, rel.poly_unknown, rows.empty, rows.large_1e5, rows.large_1e6, rows.single, schema.drift, soft.deleted_mix, sort.nulls, sort.ties, str.case, str.empty_ws, str.large_1mb, str.like_meta, str.limit, str.quoting, time.dst, time.offset, time.precision, time.range, tree.eager_depth, tree.self_ref_50, uni.astral, uni.bidi_invisible, uni.normalization, wide.120cols
- **C** 9/22 covered; uncovered: conc.32, pg.schema, replica, rt.current_thread, savepoint.d2, savepoint.d5, sqlite.memory, sqlite.wal, stmt_cache.evict, stream.interleaved, tx.failed, tx.repeatable_read, tz.non_utc
- **E** 13/33 covered; uncovered: conn.drop_before_stmt, lock_timeout, migration.concurrent_runner, migration.failed_stmt, migration.interrupted, pool.closed, race.double_claim, race.fk, race.stale, race.unique, read_only_write, schema.changed_under_cache, server.down, sqlite.busy, sqlite.busy_snapshot, violation.check, violation.exclusion, violation.fk, violation.not_null, violation.unique
- **A** 0/12 covered; uncovered: analytics, booking, cms, commerce, holdout1, holdout2, jobs, ledger, legacy, messaging, saas, social

Uncovered 2-way cells, by F group (a test per group closes most of its row):

- rel: 827
- filter: 773
- find: 653
- write: 415
- migrate: 377
- agg: 365
- type: 305
- tx: 247
- conn: 212
- runner: 209
- bulk: 197
- lock: 187
- page: 187
- preload: 184
- valid: 183
- order: 143
- soft: 130
- batch: 129
- hook: 117
- select: 111
- join: 107
- model: 33
- set: 26
- cte: 23
- window: 21
- enumv: 16
