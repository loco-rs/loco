# Gaps, group associations_inverse

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | associations__inverse_associations__test_unscope_does_not_set_inverse_when_incorrect, associations__inverse_associations__test_or_does_not_set_inverse_when_incorrect | `inverse-seed-unchecked-key`, both databases: a collection query widened by `unscope(Where)` or `or(..)` gives every row the collection's owner as its inverse, also a row whose foreign key names another owner | set the inverse only when the row's foreign key equals the owner's key | - |
