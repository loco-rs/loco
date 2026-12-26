# Gaps, group serialization

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| serialization | adapters__sqlite3__json__test_default, adapters__sqlite3__json__test_default_before_type_cast | `unsaved-json-default`: an unsaved record reads `None` for a JSON column with a literal default (Rails: the default document) | read JSON defaults in `write/unsaved.rs` | - |
| serialization | adapters__sqlite3__json__test_invalid_json_can_be_updated, json_attribute__test_invalid_json_can_be_updated | `json-parse-report`: invalid JSON in a `LenientJson` column reads as `None` without a report (Rails: `assert_error_reported(JSON::ParserError)`) | report the parse error through the notifications | - |
# Gaps of the `serialization` tests
| serialization | `messagepack-associations`: message_pack__test_roundtrips_record_and_cached_associations, message_pack__test_roundtrips_new_record_status | `MessagePackRecord::dump` writes the columns only. Rails writes the loaded associations too, so the record that is read back answers `post.author` and `post.comments` without a query. A loaded association is dropped without an error | `dump`/`load` for a record loaded with `.includes(..)` | n/a |
