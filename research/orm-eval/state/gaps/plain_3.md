# Gaps, plain ports from binary_test to inheritance_test

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| querying | `raw-query-async`: finder__test_find_with_entire_select_statement, finder__test_count_by_sql | `raw::query` has no background form; Rails' `async_find_by_sql` and `async_count_by_sql` answer a Promise | `raw::query(..).load_async()` | n/a |
| querying | `multiple-rows-relation`: finder__test_sole_record_exceeded_record_accessor | `Error::MultipleRows` holds only the name of the model; Rails' `SoleRecordExceeded#record` is the relation, which can be counted | the query on `Error::MultipleRows` | n/a |
| encryption | `ciphertext-for-persisted`: encryption__encryptable_record_api__test_ciphertext_for_returns_the_persisted_ciphertext_for_a_non_deterministically_encrypted_attribute | `record.ciphertext_for("title")` of an unchanged non-deterministic attribute encrypts again and answers a new text; Rails answers the stored ciphertext | keep the stored text beside the value a row is read with | n/a |
| persistence | `sti-abstract-parent-base`: inheritance__test_inheritance_base_class | a subtype below an abstract class in a single-table family (`SubAbstractStiPost < AbstractStiPost < Post`) answers `base_class_name() == "Post"` and `base_class() == false`; Rails answers its own name and true. No error | a subtype that is declared its own base class | n/a |
