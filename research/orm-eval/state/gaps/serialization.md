# Gaps, group serialization

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| serialization | adapters__sqlite3__json__test_default, adapters__sqlite3__json__test_default_before_type_cast | `unsaved-json-default`: an unsaved record reads `None` for a JSON column with a literal default (Rails: the default document) | read JSON defaults in `write/unsaved.rs` | - |
| serialization | adapters__sqlite3__json__test_invalid_json_can_be_updated, json_attribute__test_invalid_json_can_be_updated | `json-parse-report`: invalid JSON in a `LenientJson` column reads as `None` without a report (Rails: `assert_error_reported(JSON::ParserError)`) | report the parse error through the notifications | - |
