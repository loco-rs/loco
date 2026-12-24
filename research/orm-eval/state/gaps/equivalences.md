# Gaps, group equivalences

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | associations__has_one_associations__test_has_one_with_touch_option_on_nonpersisted_built_associations_doesnt_update_parent | `has-one-build-reads-the-stored-record`: `build_special_bulb` reads the record that is stored for the car before it holds the new one (one query for two builds); `build` of loco-orm reads nothing | `build` stays without a query; a form that reads the stored record first | - |
| associations | associations__has_one_associations__test_polymorphic_has_one_with_touch_option_on_update_will_touch_record_by_fetching_from_database_if_needed | `touch-reads-the-record`: Rails reads the chef and then touches it (5 statements with the savepoint); loco-orm sends one `UPDATE` by the key of the designer (4). The row that is written is the same | read the record that is touched when nothing loaded it | - |
