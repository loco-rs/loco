# Gaps, group associations_has_one

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| inverse_of | associations__inverse_associations__test_with_has_many_inversing_does_not_add_duplicate_associated_objects (`built-record-inverse`) | `Interest.new(human: human)` for an unsaved human, then `human.interests << interest`, holds the interest once. The interest cannot name an unsaved human (D110) | none | - |
