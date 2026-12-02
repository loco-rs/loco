# T1c — R17/D53 re-judgement under D60, coordinator fixes, slug normalisation

510 rows edited in 51 shards (triage fields only). `manifest.py lint`: ok (10200 rows); tomllib + STATUS_RE pass on every shard.
Result: **0 rows cite D53**. R17 = 470 (D60 299, D47 171). Every D60 row has one `spec:` tag. `counts.toml` not regenerated (not mine).

## 1. The 366 na(R17)/D53 rows
| to | rows | groups |
|---|---|---|
| R17/D60 `spec:11:merge` | 50 | relation/merging_test (32), relation_test merging (15), relations_test, left_outer_join merges |
| R17/D60 `spec:12.16` (5 hooks) | 37 | callbacks_test 15, transaction_callbacks_test 21, transactions_test after_rollback 1 |
| R17/D60 `spec:12.24` (no schema.rb) | 19 | active_record_schema_test 5 (Schema.define), tasks/database_tasks_test 14 (dump/load/filename) |
| R17/D60 `spec:12.7` (typed `new`) | 16 | relation-scoped `new/build/create`, `create_with`, `scope_for_create`, insert_all `create_with` |
| R17/D60 `spec:11:readonly` | 15 | readonly_test 13, relations_test, has_many readonly association |
| R17/D60 `spec:12.5` (always separate) | 14 | references/order "triggers eager loading", auto-added references, to_sql on eager_load |
| R17/D60 `spec:11:unscope` 13, `:rewhere` 12, `:extending` 11, `:annotate` 10 | 46 | relations_test unscope, where_chain rewhere/extended, relation_test annotation |
| R17/D60 `spec:11:association-extensions` 7, `:find_or_initialize_by` 6, `:association-create` 6 | 19 | extension_test, has_many `extend:`; first_or_initialize; `author.books.insert_all` |
| R17/D60 `spec:12.30` 5, `:12.20` 5, `:12.8` 4, `:12.9` 2, `:11:only` 2, `:11:optimizer_hints` 2 | 20 | batches error_on_ignore; tz interpolation/tz_aware; dirty PK; restrict_with_error; except/only |
| na(R10) | 64 | schema_dumper_test (per brief; §12.24 would also fit) |
| na(R06) 2, R16 2, R15 1, R12 1 | 6 | association default_scope + uniqueness in `scoping`; finder deprecation; SQLite `foreign_keys: false`; Arel `comment` |
| port | 6 | drop_table multi-table irreversible (3), update_all/update_counters + lock_version (2, caller sets it, §6.5), invert_where (1) |
| deferred | 54 | association-callbacks 11, change-table 10, migration-paths 8, schema-comments 6, suppress 6, table-name-prefix 6, attr-readonly 3, primary-key-prefix-type 2, rename-index 1, validation-contexts 1 |

## 2. Coordinator fixes (83 rows)
| from → to | rows |
|---|---|
| na(R17)/D47 → na(R01) (strict_loading_test, lazy load of a HABTM; subject is strict loading) | 5 |
| na(R11) → R17/D60 `spec:12.8` (dirty_test model-level dirty API) | 16 |
| deferred(relation_include) → port (`include?`/`member?` via exists) | 11 |
| na(R06) → R17/D60 `spec:11:unscope` 26 (or_test 3, default_scoping unscope of non-default clauses 22, relation_scoping `unscope(:annotate)` 1), `spec:11:extending` 1 | 27 |
| na(R09) → R17/D60 readonly 4, merge 3, extending 3, regroup 1, `spec:12.7` 1; → deferred(attr-readonly) 4 (persistence_test) | 16 |
| na(R11) → R17/D60 `spec:12.7` 7 (create_with in default/named scoping), `spec:11:unscope` 1 | 8 |
Left alone, judged correct: R06 rows that unscope a real default_scope (has_many/hmt/eager, default_scoping 269/574/592/602), `scoping` blocks (R06), marshal (R09), dup readonly (R09), custom attribute writer (R11), dirty_test partial-writes/serialized/virtual rows (R11).

## 3. Slugs normalised (61 rows)
`index-if-exists`, `migration-if-exists`, `migration-if-exists-options`, `drop_table_if_exists` → `ddl-if-exists`; `unique-constraints` → `unique-constraint`; `exclusion-constraints` → `exclusion-constraint`; snake_case → kebab-case (`disable-joins`, `implicit-order-column`, `query-constraints`, `record-timestamps`, `touch-columns`, `timestamps-index`, `partitioned-tables`, `insert-returning-columns`, `upsert-expression-target`, `create-table-force-cascade`). `change-table-bulk` kept separate from `change-table` (depends on it).

## 4. Backlog: deferred features (359 rows, 54 slugs)
disable-joins 34 · in-batches-relation 28 · reset-counters 20 · schema-comments 16 · exclusion-constraint 15 · ddl-if-exists 13 · unique-constraint 12 · change-table-bulk 12 · association-callbacks 11 · table-name-prefix 11 · implicit-order-column 10 · change-table 10 · is-distinct-from 10 · batches-custom-columns 8 · foreign-key-validate 8 · migration-paths 8 · touch-later 8 · attr-readonly 7 · attribute-normalization 7 · validation-contexts 7 · batches-range 6 · record-timestamps 6 · rename-index 6 · secure-token 6 · suppress 6 · touch-columns 6 · regexp-match 6 · update-all-joined-expr 5 · touch-all 5 · instance-dependent-association-scope 4 · check-validate 4 · lazy-transactions 4 · required-has-one 3 · query-constraints 3 · index-include 3 · migration-timestamp-validation 3 · relation-update 3 · unique-case-insensitive 3 · association-extensions 2 · primary-key-prefix-type 2 · create-table-as 2 · unique-conditions 2 · named-window 2 · lateral 2 · and 1 each: dependent-destroy-async, insert-returning-columns, upsert-expression-target, partitioned-tables, pg-extensions, create-table-force-cascade, xml-column, migration-filter, internal-metadata, timestamps-index

## 5. SPEC gaps to consider before W1 (ranked: rows × user value)
1. **Migration ops** — ddl-if-exists 13, change-table 10 (+bulk 12), schema-comments 16 (change_column_comment/change_table_comment), rename-index 6, check/foreign-key `validate` 12: 69 rows; every real app uses them; cheap to add to §10.2 as recorded ops.
2. **reset-counters** 20 — §6.6 has counter_cache but no repair verb; high value, one function.
3. **Batches** — in-batches-relation 28, batches-custom-columns 8, batches-range 6 (start/finish): 42 rows; `batches` exists, options are small.
4. **is-distinct-from** 10 — null-safe comparison of `Option<T>` columns; fits §3.2, high value for typed conds.
5. **Touch options** — touch-later 8, touch-columns 6, touch-all 5 (19); medium.
6. **PG constraints** — unique-constraint 12, exclusion-constraint 15 (27); medium (PG only, §13 Unsupported on SQLite).
7. **attr-readonly** 7, **validation-contexts** 7 — medium; readonly column = no update setter (compile-time).
8. **disable-joins** 34 — most rows, low value (multi-db through-associations); keep deferred.

## 6. Not features — §11/§12 rows to add so these become R17/D60 (owner decision)
- **migration-paths** 8: migrations are a compile-time `migrations!` list (§10.1), not files discovered on disk. Add a §12 row.
- **suppress** 6, **association-callbacks** 11: same rationale as §12.16; add "not provided" to §11.2/§11.3.
- **table-name-prefix** 11, **primary-key-prefix-type** 2: names are exact strings (§2.2); add a §12 row if never wanted.
- Weakly-covered tags worth an explicit §11 row: `create_with` / relation-scoped `new/build/create` (24 rows on `spec:12.7`); `except` (filed under `only`); association `insert_all` (filed under `association-create`); association extensions (the §11.3 row gives a replacement, not "not provided").

## 7. Open issues for the coordinator
- D47 is cited by 19 non-HABTM rows (delegated_type_test 12 → `spec:11:delegated_type`?; eager_load_includes_full_sti_class 4 → R05?; has_many deleting_by_integer/string_id, self_type_mismatch 3). Not in my brief; unchanged.
- 2 rows in eager_test are `deferred(association-extensions)` while 7 rows sit on `spec:11:association-extensions`; settle one way.
- dirty_test partial-writes rows (partial_update/insert, 6) are R11, but "changed columns only" (§11.2) may make them `port`.
- schema_dumper_test → R10 per brief; if the owner prefers §12.24, it is a single-shard flip.
