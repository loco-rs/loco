# Gaps, plain ports from binary_test to inheritance_test

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| querying | `grouped-distinct-count`: calculations__test_apply_distinct_in_count, calculations__test_distinct_joins_count_with_group_by, calculations__test_distinct_count_with_group_by_and_order_and_limit | a grouped `count` after `distinct` sends `SELECT DISTINCT <key>, COUNT(*)` and counts the joined rows; Rails sends `COUNT(DISTINCT <primary key>)` per group (posts left joined to comments by type: 14, 3, 1 for 9, 1, 1). No error | `Grouped::count` reads `distinct` as `Grouped::sum` does | n/a |
| querying | `grouped-merge`: calculations__test_group_by_multiple_same_field | a grouped query has no `merge`, so a relation cannot be merged with itself and keep its group key once | `Grouped::merge` | n/a |
| querying | `group-by-relation-nil`: calculations__test_calculation_grouped_by_association_doesnt_error_when_no_records_have_association | `group_by_relation` leaves out the group whose key is NULL or names no record; Rails answers it under `nil` | `(Option<Target>, i64)` | n/a |
| misc | `fixture-set-names`: fixtures__test_fixture_table_names, fixtures__test_fixture_table_names_2, fixtures__test_create_symbol_fixtures | a `Fixtures` does not list its sets, and a set is named by the table of its model, not by its file (`collections` read as `Course`) | `Fixtures::names()` | n/a |
| misc | `fixture-cache-one-set`: fixtures__test_cache | a `FixtureCache` keeps only the last set it loaded, so loading `authors` after `categories` writes `categories` again on the next call; Rails keeps each set of the connection | drop only the sets whose tables the new one clears | n/a |
