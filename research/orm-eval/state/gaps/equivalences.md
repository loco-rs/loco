# Gaps, group equivalences

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | associations__has_one_associations__test_polymorphic_has_one_with_touch_option_on_update_will_touch_record_by_fetching_from_database_if_needed | `touch-reads-the-record`: Rails reads the chef and then touches it (5 statements with the savepoint); loco-orm sends one `UPDATE` by the key of the designer (4). The row that is written is the same (D3956) | left: the same row gets the same stamp with one statement less | - |
