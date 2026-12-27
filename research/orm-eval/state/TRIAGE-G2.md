# TRIAGE-G2: re-judge of the arel and migrations areas (D66, D67)

Scope: every manifest row with area `arel` (709) and `migrations` (951). Changed rows keep their old status in a
`g2:was:<old>` tag. Rows of other areas were not touched. `manifest.py lint` passes (10200 rows).

Changed rows: arel 119, migrations 86 (205 in total).

## Counts before and after


### arel (119 rows changed)

Before: deferred(bitwise-ops) 6, deferred(date-extract) 2, deferred(from-subquery) 3, deferred(full-join) 1, deferred(is-distinct-from) 10, deferred(lateral) 2, deferred(named-window) 20, deferred(regexp-match) 6, deferred(set-ops) 2, na(R03) 24, na(R04) 2, na(R12) 455, na(R15) 23, port 153

After: compile-fail 2, deferred(annotate) 1, deferred(bitwise-ops) 6, deferred(cte-materialized) 2, deferred(date-extract) 2, deferred(from-subquery) 3, deferred(full-join) 1, deferred(grouping-sets) 9, deferred(is-distinct-from) 11, deferred(lateral) 2, deferred(named-window) 20, deferred(regexp-match) 6, deferred(set-ops) 2, na(R03) 45, na(R04) 7, na(R09) 3, na(R12) 337, na(R15) 23, port 227


### migrations (86 rows changed)

Before: compile-fail 27, deferred(change-table) 13, deferred(change-table-bulk) 14, deferred(check-validate) 4, deferred(create-table-as) 2, deferred(create-table-force-cascade) 1, deferred(database-tasks) 69, deferred(ddl-if-exists) 34, deferred(enum-rename) 5, deferred(exclusion-constraint) 15, deferred(foreign-key-validate) 8, deferred(index-include) 3, deferred(instrumentation) 2, deferred(internal-metadata) 12, deferred(interval) 1, deferred(migration-copy) 11, deferred(migration-filter) 1, deferred(migration-paths) 8, deferred(migration-timestamp-validation) 5, deferred(multi-db) 2, deferred(pg-extensions) 3, deferred(pg-schemas) 4, deferred(primary-key-prefix-type) 3, deferred(reference-key-type) 2, deferred(rename-index) 6, deferred(schema-comments) 16, deferred(schema-dump) 96, deferred(schema-reflection) 58, deferred(table-name-prefix) 11, deferred(unique-constraint) 20, deferred(virtual-table) 4, deferred(xml-column) 1, na(R02) 1, na(R07) 2, na(R09) 11, na(R12) 11, na(R15) 37, na(R16) 64, na(R17) 1, port 363

After: compile-fail 29, deferred(change-table-bulk) 16, deferred(check-validate) 4, deferred(create-table-as) 2, deferred(create-table-force-cascade) 1, deferred(database-tasks) 24, deferred(ddl-if-exists) 38, deferred(enum-rename) 5, deferred(exclusion-constraint) 15, deferred(foreign-key-validate) 8, deferred(index-include) 3, deferred(instrumentation) 2, deferred(internal-metadata) 12, deferred(interval) 1, deferred(migration-copy) 11, deferred(migration-filter) 1, deferred(migration-paths) 8, deferred(migration-timestamp-validation) 5, deferred(multi-db) 2, deferred(pg-extensions) 4, deferred(pg-schemas) 4, deferred(primary-key-prefix-type) 3, deferred(reference-key-type) 2, deferred(rename-index) 6, deferred(schema-comments) 19, deferred(schema-dump) 93, deferred(schema-reflection) 56, deferred(table-name-prefix) 13, deferred(unique-constraint) 20, deferred(virtual-table) 4, deferred(xml-column) 1, na(R02) 1, na(R07) 2, na(R09) 57, na(R12) 11, na(R15) 37, na(R16) 46, na(R17) 1, port 384

## Deferred slugs

All slugs used are listed in SPEC-CAPS.md except these three:

- `cte-materialized` (new): `Cte` with MATERIALIZED / NOT MATERIALIZED (arel to_sql rows 127, 128).
- `grouping-sets` (new): CUBE, ROLLUP, GROUPING SETS (9 rows in arel/visitors/postgres_test).
- `reference-key-type` (already in the manifest before this pass, not in SPEC-CAPS): `add_reference type:` rows.

## What moved and why

- arel: R12 rows that assert emitted SQL for a typed-buildable query became port (Case, Cte, Union, Table/Attribute helpers). String-fragment subjects (BoundSqlLiteral, SqlLiteral, `from("expr")`) became R03. Runtime coercion rows became R04 or R09. A quoted string LIMIT became compile-fail.
- migrations R16 (compat): rows whose assertion also holds for current behaviour became port (or the deferred slug of the feature they exercise). Version-specific legacy rows stay R16.
- migrations database-tasks: mock-only `assert_called*` rows became R09 (45 rows). Rows asserting a DB effect or output stay deferred(database-tasks).
- migrations `deferred(change-table)`: SPEC-CAPS says change_table is IN as its individual ops, so those rows became port; bulk semantics became change-table-bulk; the `if_exists` rows became ddl-if-exists.
- Catalog reads that only observe a DDL effect (`foreign_keys(...)`) are harness work, so those rows became port. Rows where `column_exists?`, `index_exists?` and similar are the subject stay deferred(schema-reflection).

## Hard calls

1. `to_sql` Case rows 117-119, 121 (R12 to port): they assert CASE SQL for `case().when().otherwise()`, which is in SPEC section 3.
2. `to_sql` Cte MATERIALIZED rows: SPEC `#[cte]` has no materialization hint, so a new slug.
3. CUBE / ROLLUP / GROUPING SETS: no SPEC verb, new slug `grouping-sets` instead of R12.
4. `to_sql` LIMIT 'omg' (row 31): the typed limit rejects a string at compile time, so compile-fail.
5. `Arel.sql("expr")` as FROM or table (rows 110, 123, 125): the string fragment is the subject, so R03.
6. command_recorder `record`/`send` rows (2, 6): ops are recorded per section 10.6, so port rather than R09.
7. `invert_change_table` (9): port by the change_table mock addendum; the bulk variant (10) is change-table-bulk.
8. database_tasks mock-only rows (45): R09 per D67, even though the subject is a missing feature, because the assertion is the mock call.
9. database_tasks `target_version` / `check_target_version` / migrate-output rows: no mock and no schema effect, so they stay deferred(database-tasks).
10. compatibility rows 12, 30, 33, 37 (R16 to port): the assertion holds for current behaviour.
11. compatibility 31 (non-boolean change_column_null on 7.1): compile-fail, since `from:/to:` cannot be spelled in the typed API.
12. compatibility 44-50 (precision 6, polymorphic index names): run on the Migration[7.0] class, matching current behaviour, so port.
13. compatibility rows 51-59 (legacy integer primary keys): version-specific legacy, kept R16.
14. foreign_key `test_foreign_keys` (0, 7): the catalog read observes the DDL, so port rather than schema-reflection.
15. references_foreign_key 13 (polymorphic + foreign_key): the type system has no such combination, so compile-fail.
