# Gaps, group querying_relation

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| querying | relations__test_method_with_blank_value | `blank-raw-text`, both databases: Rails drops a blank string given to a method that takes a list. loco-orm drops it in `order(raw_expr(""))` and `joins_sql("")`; `annotate("")` writes `/*  */`, `optimizer_hints("")` writes `/*+  */`, `select(raw_expr(""))` writes an empty select list (a syntax error on SQLite) and `group(raw_expr(""))` writes `GROUP BY ()` | the same check for a blank text in `annotate`, `optimizer_hints`, `select` and `group` | - |
