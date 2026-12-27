# Gaps, group equivalences

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | associations__has_one_associations__test_polymorphic_has_one_with_touch_option_on_update_will_touch_record_by_fetching_from_database_if_needed | `touch-reads-the-record`: Rails reads the chef and then touches it (5 statements with the savepoint); loco-orm sends one `UPDATE` by the key of the designer (4). The row that is written is the same (D3956) | left: the same row gets the same stamp with one statement less | - |
| associations | associations__belongs_to_associations__test_belongs_to_with_touch_option_on_touch_and_removed_parent | `touch-reads-the-record`: Rails reads the old parent and then touches it (4 statements with the transaction); loco-orm sends the `UPDATE` alone (3). The same rows get the same stamp (D3956, D5057) | left: one statement less | - |
| associations | associations__belongs_to_associations__test_belongs_to_with_touch_option_on_touch_and_reassigned_parent | `touch-reads-the-record`: Rails reads the old parent and then touches it (5 statements with the transaction); loco-orm sends the `UPDATE` alone (4). The same rows get the same stamp (D3956, D5057) | left: one statement less | - |
