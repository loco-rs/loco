# Gaps, group querying_relation

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| querying | relations__test_method_with_blank_value | `blank-raw-text`, both databases: Rails drops a blank string given to a method that takes a list. loco-orm drops it in `order(raw_expr(""))` and `joins_sql("")`; `annotate("")` writes `/*  */`, `optimizer_hints("")` writes `/*+  */`, `select(raw_expr(""))` writes an empty select list (a syntax error on SQLite) and `group(raw_expr(""))` writes `GROUP BY ()` | the same check for a blank text in `annotate`, `optimizer_hints`, `select` and `group` | - |
| adapters | adapters__postgresql__bit_string__test_default | `unsaved-default-types`, both databases: `Model::new().unsaved(db)` holds NULL for a column whose literal default is a date, a timestamp, JSON or a bit string (Rails' `Model.new` holds the default); `create()` stores the default | read every type's literal default in `write/unsaved.rs` `parse`, not only numbers, booleans and text | - |
