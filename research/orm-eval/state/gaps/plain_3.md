# Gaps, plain ports from binary_test to inheritance_test

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| querying | `raw-query-async`: finder__test_find_with_entire_select_statement, finder__test_count_by_sql | `raw::query` has no background form; Rails' `async_find_by_sql` and `async_count_by_sql` answer a Promise | `raw::query(..).load_async()` | n/a |
| querying | `multiple-rows-relation`: finder__test_sole_record_exceeded_record_accessor | `Error::MultipleRows` holds only the name of the model; Rails' `SoleRecordExceeded#record` is the relation, which can be counted | the query on `Error::MultipleRows` | n/a |
