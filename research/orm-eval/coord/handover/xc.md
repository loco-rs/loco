# XC handover (branch claude/orm-unit-xc)

Tip: see the HANDOVER reply (the commit that adds this file). Base is merged up to coord b23341880+ (merge before every push).

## Built this stretch (all pushed except D2225, see "in progress")
D2206-D2210 corpus apps (migrationsx2, callbacksx3, touchx, nestedattrsx2, dependentx2); D2212/D2213 adapter work; D2214 multiparameter (37 rows) + `migrate::type_to_sql`;
D2216 raw order text reversal (`OrderAst.bare`, `compose::reverse_all`, `IrreversibleOrderText`); D2218 unsafe_raw_sql string rows (`RawCond::expr`);
D2219 sanitize disallow_raw_sql rows; D2220 `Query::join_sql` / `from_text`; D2221 order text under eager_load limit + `Select::count` eager distinct + unscope Arel.sql;
D2222 references / `eager_loading?` (`Query::references_values`, `is_eager_loading`, `with(..)` promoted to a join at all/all_with/to_sql); D2223 string joins (scoping, readonly, duplicate joins, update_all string joins, `order_values`);
D2224 `Select::with_related` + `Keyed::find_present`; D2225 raw SQL beside an include (see below). Guide §587-588 hold references and raw text.

## In progress
- Commit "Raw SQL beside an include ... (D2225)": 4 ports in `loco-orm-conformance/tests/associations_eager/associations__eager_xc.rs` (SQLite pass); a PG + perturb + associations_eager/querying SQLite regression was started (results in the scratch file; rerun: `cargo test -p loco-orm-conformance --test associations_eager eager_xc` on PG with ORM_PG_URL=postgres://orm:orm@localhost/orm_test ORM_DIALECT=postgres, ORACLE_PERTURB=1).
  Library parts of that commit (check they are green before pushing): `render/` unchanged; `query/references.rs::tables_in_string` (join text counts as joined), `expr.rs` blank order text dropped.
- Ids to report for flipping once pushed: eager `associations__eager__test_calculate_with_string_in_from_and_eager_loading`, `..._with_two_tables_in_from_without_getting_double_quoted`, `..._eager_association_loading_with_belongs_to_and_order_string_with_unquoted_table_name`, `..._with_quoted_table_name`.

## Rows left (all na(R03) at last look; check status on base first)
- eager_test: 111 loading_association_with_string_joins (association scope with a string join), 1365 join_eager_with_empty_order (blank order is dropped now; needs `eager_load(RPost::comments).filter(Comment::body.eq(..)).first`), 1482 preloading_associations_with_string_joins_and_order_references (library ready: `with(Author::posts).join_sql("LEFT JOIN posts ON ..").order_by(raw_expr("posts.title DESC")).first` should be 2 statements, then reading `posts` sends none), 1501 including_association_based_on_sql_condition.
- has_many 53 should_generate_valid_sql (reorder by `posts.comments_count` desc on an association scope), 673 find_should_append_to_association_order (`order_values` exists: needs an association whose order is the text `id DESC`); habtm 582 / 699 / 706; join_model 91 / 404 / 775; has_many_through 1201 / 1517; inner_join 43 (alias tracking must count table names in join text) / 104 (`Author.joins({})` no JOIN); cascaded_eager_loading 44.
- where_test 384 / 392 (empty hash with table name), finder_test 519 (having on an aliased select), calculations_test 895 (from with a different table), named_scoping 406 (spaces in scope names), relations 231 / 249 / 255 (`from(relation, alias)`, grouped average over a text column, eager loading in from).
- XA now holds the na(R17) association rows; XP holds arel R03 and merging/XF: do not retake.

## Rulings pending
None. Coordinator approved the full references build; unscope unknown_column and merging order rows belong to XP/XF.

## Things a successor must know
- Manifest status edits are blocked by the auto-mode classifier: send row ids to the coordinator; do not edit `manifest/**/*.toml` statuses.
- Next free decision id: D2226. Guide sections: next is the highest § in guide/index.md + 1 (put new sections on a topic page, not querying.md).
- Cargo only via `scripts/orm/cargo.sh`, CARGO_BUILD_JOBS=2; `cargo fmt --all` rewrites `loco-orm/tests/st_distinct_order.rs`: `git checkout` it before committing. PG: `pg_ctlcluster 16 main start` if down.
- `Query::select` has no `L: LoadSet` bound (adding one cascades); eager-ness for `Select` is `SelectAst.eager_key`, set in `EagerArg::loads`.
- `readonly?` of a record is its type (`Readonly<T>`); the port uses a local trait. `Developer` conformance model carries an extra `first_name` column: use a local model when a port compares the select list (see `OrderedDeveloper` in `scoping__relation_scoping.rs`).
- Known flaky (not mine): lib test `driver::slots::tests::a_full_pool_times_out_then_serves_in_order` under load.
