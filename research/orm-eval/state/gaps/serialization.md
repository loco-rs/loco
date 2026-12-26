# Gaps, group serialization

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| serialization | adapters__sqlite3__json__test_invalid_json_can_be_updated, json_attribute__test_invalid_json_can_be_updated | `json-parse-report`: invalid JSON in a `LenientJson` column reads as `None` without a report (Rails: `assert_error_reported(JSON::ParserError)`) | report the parse error through the notifications | - |
# Gaps of the `serialization` tests
