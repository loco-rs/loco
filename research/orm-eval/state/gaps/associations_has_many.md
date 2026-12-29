# Gaps of the `associations_has_many` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| has_many | associations__has_many_associations__test_assign_ids_ignoring_blanks, associations__has_many_associations__test_ids_writer_with_composite_primary_key_and_string_ids (`ids-writer-casts`) | the ids writer drops blanks and casts strings to keys. An id list is typed (D6402) | an ids writer that takes `AttributeInput`s | - |
| has_many | associations__has_many_associations__test_association_proxy_transaction_method_starts_transaction_in_association_class (`association-transaction`) | `post.comments.transaction { }` opens the block on the database of the comments. A transaction belongs to a database (D6433) | `transaction` on a relation | - |
| has_many | associations__has_many_associations__test_in_memory_replacements_sets_inverse_instance (`built-record-inverse`) | a bulb put in the loaded collection holds the car in hand (D110) | none | - |
