# Gaps, group arel

These ports send a statement that `tools/equiv_replay.py` shows to give another result than Rails' recorded text.

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| arel | arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notequal_should_handle_false, arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_trueclass | `arel-abstract-boolean`, SQLite: Arel's test connection quotes a boolean as `'t'` / `'f'`; a SQLite boolean column holds 1 / 0, so the two conditions choose other rows. loco-orm binds 1 / 0, as Rails' own SQLite adapter writes | none (the recorded text is the test connection's, not the SQLite adapter's) | - |
| arel | arel__insert_manager__test_insert_inserts_time | `arel-time-with-zone`, SQLite: the test connection writes `Time#to_s`, with ` +0000`; SQLite stores that text, loco-orm stores the time without a suffix, as Rails' own SQLite adapter does | none | - |
| arel | arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_bitwisexor | `arel-caret`, both databases: Rails writes `a ^ b`, a syntax error on SQLite and a power on PostgreSQL. `bit_xor` computes the exclusive or on both | none, D2163 | - |
| arel | arel__insert_manager__test_insert_works_with_multiple_values, arel__crud__test_insert_should_call_insert_on_the_connection | `raw-insert-text-into-integer`, PostgreSQL: `VALUES ('1')` is an untyped literal that takes the column's type; `InsertValue::bound("1")` is sent as text and refused for an integer column | an `InsertValue` that writes a quoted, untyped literal | - |
| arel | arel__visitors__to_sql__test_the_to_sql_visitor_nodes_union_encloses_select_statements_with_parentheses, arel__visitors__to_sql__test_the_to_sql_visitor_nodes_unionall_encloses_select_statements_with_parentheses | `arel-union-parentheses`, SQLite: Rails writes `( (SELECT ..) UNION (SELECT ..) )`, a syntax error on SQLite. loco-orm wraps each member in a derived table, which runs | none | - |
| arel | arel__table__test_new_ignores_as_if_it_equals_name | `arel-alias-equals-name`, both databases: `from_alias` with an alias spelled like the table writes `"users" AS "users"`; Rails drops such an alias. The rows are the same | drop the alias when it equals the table name | - |
