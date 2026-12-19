# T1c — re-judging the R17/D53 rows, the coordinator fixes and slug normalisation

The owner's mid-task rule replaces D60: **a feature the SPEC lacks is a gap, not an exclusion.** The rule was applied to every row this pass touched.
I edited 510 rows in 51 shards, changing only triage fields. `manifest.py lint` passes (10200 rows), and every shard passes tomllib and STATUS_RE.
**After this pass, no row cites D53 or D60, and the pass created no R17 rows.** The only R17 rows left are 171 rows on D47, which this pass did not touch (see §6).
Rows that were R17 because of a SPEC §11 or §12 entry now carry `deferred(<slug>)` plus a pointer tag `spec-gap:11:<verb>` or `spec-gap:12.<n>`. A row now needing HABTM carries `needs:habtm`.
`counts.toml` has not been regenerated; it is not one of my files.

## 1. Final status of the 510 rows
| status | rows | from |
|---|---|---|
| deferred | 420 | 289 of the 366 R17/D53 rows, 70 coordinator-fix rows, 61 renamed slugs |
| na(R10) | 64 | schema_dumper_test (the brief's example: schema dumping is R10) |
| port | 17 | relation `include?`/`member?` via exists (11), drop_table on several tables is irreversible (3), update_all/update_counters with lock_version set by the caller (§6.5) (2), invert_where (1) |
| na(R09) | 3 | extension `const_get` on a Ruby constant (1); relations_test "loaded relations cannot be mutated by merge!/extending!" (2, back to R09) |
| na(R06) 2, R16 2, R15 1, R12 1 | 6 | association default_scope and uniqueness inside `scoping`; finder deprecation; SQLite `foreign_keys: false`; Arel `comment` node |
| na(R17) | 0 | |

## 2. Moves, by old status → new status
- **na(R17)/D53 (366 rows):** 289 → deferred, 64 → R10, 6 → port, 2 → R06, 2 → R16, 1 → R15, 1 → R12, 1 → R09.
- **na(R11) (24 rows):** 16 model-level dirty_test rows → deferred(dirty-tracking); 7 create_with rows → deferred(create-with); 1 → deferred(unscope).
- **na(R06) (28 rows):** unscope of a clause that is not a default_scope → deferred(unscope) (26: or_test 3, default_scoping 22, relation_scoping 1); `respond_to_extending` (named_scoping_test) → deferred(relation-extending) (1); relation_scoping `unscope(:annotate)` is counted in the 26.
- **na(R09) (16 rows):** readonly-records 4, attr-readonly 4 (persistence_test), relation-extending 3, relation-merge 2, create-with 1, regroup 1; 2 rows stay R09.
- **na(R17)/D47 → deferred(strict-loading) (5 rows):** strict_loading_test rows on a HABTM relation. No explicit load can express them without HABTM.
- **deferred(relation_include) → port (11 rows).**
- **Slugs (61 rows):**
  - `index-if-exists`, `migration-if-exists`, `migration-if-exists-options` and `drop_table_if_exists` → `ddl-if-exists`.
  - `unique-constraints` → `unique-constraint`; `exclusion-constraints` → `exclusion-constraint`.
  - snake_case → kebab-case: `disable-joins`, `implicit-order-column`, `query-constraints`, `record-timestamps`, `touch-columns`, `timestamps-index`, `partitioned-tables`, `insert-returning-columns`, `upsert-expression-target`, `create-table-force-cascade`.

Rows I left alone because they are judged correct:
- R06 rows that unscope a real default_scope (has_many, has_many :through, eager_test, default_scoping lines 269, 574, 592 and 602), and `scoping` blocks.
- Marshal and dup rows (R09); the custom attribute writer (R11).
- The dirty_test rows on partial writes, serialized attributes and virtual attributes (R11).

## 3. Backlog: deferred features (659 rows manifest-wide, 76 slugs)
relation-merge 52 · unscope 40 · disable-joins 34 · in-batches-relation 28 · create-with 24 · transaction-callbacks 22 · reset-counters 20 · dirty-tracking 20 · schema-dump 19 · readonly-records 19 · schema-comments 16 · exclusion-constraint 15 · callback-chain 15 · relation-extending 14 · eager-load-join 14 · ddl-if-exists 13 · unique-constraint 12 · change-table-bulk 12 · rewhere 12 · association-callbacks 11 · table-name-prefix 11 · annotate 10 · implicit-order-column 10 · change-table 10 · is-distinct-from 10 · association-extensions 7 · batches-custom-columns 8 · foreign-key-validate 8 · migration-paths 8 · touch-later 8 · attr-readonly 7 · attribute-normalization 7 · validation-contexts 7 · batches-range 6 · record-timestamps 6 · association-insert-all 6 · rename-index 6 · find-or-initialize 6 · secure-token 6 · suppress 6 · touch-columns 6 · regexp-match 6 · batches-order-check 5 · time-zone-aware 5 · update-all-joined-expr 5 · touch-all 5 · strict-loading 5 · instance-dependent-association-scope 4 · check-validate 4 · lazy-transactions 4 · required-has-one 3 · query-constraints 3 · index-include 3 · migration-timestamp-validation 3 · relation-update 3 · unique-case-insensitive 3

Slugs with 1 or 2 rows: primary-key-prefix-type, create-table-as, optimizer-hints, relation-only-except, unique-conditions, named-window, lateral, restrict-with-error, destroy-returns-false, dependent-destroy-async, insert-returning-columns, upsert-expression-target, partitioned-tables, pg-extensions, create-table-force-cascade, xml-column, migration-filter, internal-metadata, regroup, timestamps-index.

## 4. SPEC gaps worth adding before W1, ranked by rows and user value
1. **Query composition** (118 rows): relation-merge 52, unscope 40, rewhere 12, relation-only-except 2, regroup 1, plus relation-extending 14 (traits on `Query<M>`). Queries are already values, so `merge` and `unscope(part)` are cheap builder methods with high value.
2. **Migration operations** (69 rows): ddl-if-exists 13, change-table 10 (+ bulk 12), schema-comments 16, rename-index 6, check/foreign-key `validate` 12. Every real app uses these; they fit §10.2 as recorded operations.
3. **Callbacks** (48 rows): transaction-callbacks 22 (after_rollback, before_commit), callback-chain 15, association-callbacks 11. This means widening §6.9; the value is medium and it reopens §12.16.
4. **Batches** (47 rows): in-batches-relation 28, custom columns 8, range 6, order check 5. `batches` already exists; these are small options.
5. **Record construction** (36 rows): create-with 24, find-or-initialize 6, association-insert-all 6. Medium value; type-state makes create-with awkward.
6. **reset-counters** (20 rows): a one-function repair for the §6.6 counter_cache. High value for the cost.
7. **dirty-tracking** (20 rows), readonly-records 19 + attr-readonly 7. attr-readonly is cheap as a compile-time rule (no update setter). Model-level dirty tracking conflicts with "a model is plain data".
8. is-distinct-from 10 (high value for `Option` conditions); touch options 19; PG unique and exclusion constraints 27 (medium); eager-load-join 14, annotate 10, schema-dump 19, time-zone-aware 5 (low to medium).
9. disable-joins 34: the most rows, but low value (multi-database through-associations).

## 5. Lint conflict with the owner's rule
The owner asked for an R17 row to give its Ruby-only reason in `decision`. `manifest.py lint` rejects that: an R17 row needs `decision = "D<n>"`. I therefore filed the two Ruby-only candidates under other statuses:
- extension `const_get` → R09;
- callback inheritance → deferred(callback-chain).

If R17 should carry a reason, the lint, or a decision id for the reason text, needs to change.

## 6. Open issues for the coordinator
- **The D47 rows (171) were not re-judged under the new rule.** They are outside this brief.
  - 152 are HABTM rows; under the new rule they would become deferred(habtm).
  - 19 are not HABTM: delegated_type 12, the eager-load STI class test 4, has_many deleting by id or type 3.
- The 348 R01 rows and the R05, R06 and R11 rows the new rule names as gaps were not re-judged either. R01 rows may be `port` through an explicit load (§5.2).
- schema_dumper_test stays R10, as the brief said. schema.rb loading and the dump tasks are deferred(schema-dump). If the owner wants one treatment, the dumper rows are a single-shard flip.
- dirty_test partial-write rows (6) could be `port`: SPEC §11.2 already updates changed columns only.
