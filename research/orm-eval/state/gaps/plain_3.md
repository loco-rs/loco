# Gaps, plain ports from binary_test to inheritance_test

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| querying | `multiple-rows-relation`: finder__test_sole_record_exceeded_record_accessor | `Error::MultipleRows` holds only the name of the model; Rails' `SoleRecordExceeded#record` is the relation, which can be counted | left: `Error` has no type parameter to hold a query, and the caller still has the one it ran | n/a |
