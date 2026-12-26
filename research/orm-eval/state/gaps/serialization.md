# Gaps, group serialization

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
# Gaps of the `serialization` tests
| serialization | `messagepack-associations`: message_pack__test_roundtrips_record_and_cached_associations, message_pack__test_roundtrips_new_record_status | `MessagePackRecord::dump` writes the columns only. Rails writes the loaded associations too, so the record that is read back answers `post.author` and `post.comments` without a query. A loaded association is dropped without an error | `dump`/`load` for a record loaded with `.includes(..)` | n/a |
