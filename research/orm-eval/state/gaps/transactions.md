# Gaps, group transactions

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| transactions | `keyless-callbacks`: transactions__test_transaction_rollback_with_primarykeyless_tables | a model with `primary_key = none` cannot have `callbacks` (`after_commit`): the hooks and the commit queue go by the key | a second hooks trait for keyless models, with the commit callbacks and the row (D6205) | §12 |
