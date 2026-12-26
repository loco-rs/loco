# XP handover

Branch `claude/orm-unit-xp`. The tip is the commit that adds this note, with base `claude/zen-cerf-rrf4oa` merged in. Nothing is in
progress: every finished step is committed and pushed. Decisions are D3500–D3514; read D3509–D3514 first.

## Scope
- XP owns the arel R03 rows and the relations_test rows outside lines 1894–1981.
- XP built the association test split: `tests/associations`, `associations_eager` and `associations_belongs`.
  - Peak build memory is about 7.5 GB each with `CARGO_BUILD_JOBS=2`.
  - With 4 jobs the container ran out of memory once.
- The successor inherits all of this.

## Next: three coordinator rulings to build
Each of these is currently a compile-fail probe. Turn it into a port.

1. **SQL literals as INSERT values.** Applies to the 4 insert_manager rows:
   - `allows_sql_literals` (`VALUES (*)`)
   - `works_with_multiple_values` (`('3', DEFAULT)`)
   - `literals_in_multiple_values_are_not_escaped` (`(*), (DEFAULT)`)
   - `works_with_multiple_single_values`

   What to build:
   - Add a raw-literal value to the low-level insert builder (`loco-orm/src/raw.rs`, next to `raw::insert` / `RawCond`), so that `*` and `DEFAULT` render unescaped.
   - Typed setters stay as they are, and D1838 still holds for typed bulk insert.
   - Rails compiles these statements without running them. Port with `Sql::of(..)`, or render the raw insert and use `check_sql` on the `compiles` trace (key `L20`, `L39`, `L56` or `L74`).

   Delete these probes and their `.stderr` files:
   - `loco-orm-conformance/tests/ui/arel__insert_manager__test_insert_*.rs`
   - their `.stderr` files

   Port into `tests/arel/arel__insert_manager.rs`.
2. **A raw SET assignment.** Applies to 2 rows: select_manager `update_takes_a_string` (key `L1004`) and update_manager `set_takes_a_string` (`L90`). Both render `UPDATE "users" SET foo = bar`.
   - Add a raw SET to the low-level update builder.
   - Delete the probes `tests/ui/arel__select_manager__test_update_takes_a_string.*` and `tests/ui/arel__update_manager__test_set_takes_a_string.*`.
3. **StringJoin.** Applies to select_manager `join_sources` (`L10`, `SELECT FROM 'foo'`) and `joins_returns_string_join_sql` (`L687`, `assert_match "'hello'"`).
   - Build a raw join fragment that can be expressed, then port both.
   - `join_sql(text)` exists, but it needs a FROM table. Rails here has none.

## Arel rows waiting on oracle support
XK added an assert_raises `raises` list to the arel traces (D3038, `claude/orm-unit-xk` 499175d0, BindError messages at to_sql L805, L811, L815, L821). However, `oracle.rs` does not read `raises` yet: `verify()` refuses arel traces for non-SQL kinds. An arel `check_err` loader is needed first. Ask the coordinator who builds it, because `oracle.rs` is shared.

The rows that need it:
- to_sql BoundSqlLiteral: `refuses_mixed_binds`, `requires_positional_binds_to_match_the_placeholders`, `requires_all_named_bind_params_to_be_supplied`.
  - The raw API turns these into errors when the condition renders. Check that `RawCond` errors for all three cases.
- select_manager `join_raises_emptyjoinerror_on_empty` and table `backwards_compat_join_raises_emptyjoinerror_on_empty`.
  - `join_sql("")` currently adds nothing (Rails `compact_blank`). Rails raises EmptyJoinError here.
- Nothing is recorded for these two, so ask XK:
  - table `new_should_accept_literal_sql` (assert_equal on `rel.name`)
  - sql_literal `sql_makes_a_sql_literal_node` (must_be_kind_of)

## Arel rows needing a ruling
- to_sql `Nodes::With` and `WithRecursive` `handles_table_aliases`. Rails writes `WITH expr1 AS (SELECT * FROM "bar") … SELECT * FROM expr2`, where the CTE is named by text. Loco's CTEs are model-shaped (`Query::cte`, with a column list). Either build a text-named CTE or get a ruling on an equivalence reason.

## Relations_test outside 1894–1981
Done: D3514 ported 2 rows. Every row still na in that range is listed with its reason in D3514.md: R02 dynamic finders, R09 object protocol, R17 divergences, a generated R12 family, five R15 isolation rows, and the XC-owned raw from/order rows. If the coordinator wants R09 or R15 rows attempted, they will name them.

## Things to know
- **Flipping manifest rows:** parse the `[[test]]` blocks. Set `status`, set `decision`, and add a tag `"d35xx:was:<old status>"`.
- **Keys and equivalences:**
  - An arel `compiles` trace is keyed by its `line` field, for example `L18` in to_sql and `L14` in sql_literal.
  - Equivalences go in `manifest/sql-equivalences.d/xp.toml`. The `loco` side is raw text; the `rails` side is the compiled fragment.
  - Accepted reasons include `redundant-parentheses`, `empty-projection`, `explicit-as` (PG) and `star-vs-columns`.
- **Library pieces XP added**, all with Rails behaviour:
  - Fixtures loader (D3500).
  - In `raw.rs`: `RawCond::bind_items` (with `ListItem`), `sanitized` / `bound`, and `From<RawCond> for Cond<()>`.
  - `Query::merge_with`, `Select::select_values`, `Query::group_records`.
  - `Partial::instantiate`, `Unsaved::get`, and `#[projection]` `ATTRIBUTE_NAMES`.
  - A `#[select(expr)]` projection field is now selected AS the field name.
  - A nested eager_load back to the root table is aliased the way Rails does it.
  - A blank `having` adds nothing.
- **UI probes:** the first trybuild build takes about 6 minutes. Record with `ORM_UI_ONLY=<name> TRYBUILD=overwrite cargo test -p loco-orm-conformance --test ui`. A name-resolution error (E0599/E0425) needs `// probe-expects: EXXXX` at the end of the file.
- **Pinned UI mismatch:** the eager polymorphic UI probe mismatch is XF's re-bless. Leave it.
