# Gaps, group adapters

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| adapters | adapters__postgresql__postgresql_adapter__test_partial_index_on_column_named_like_keyword | `index-where-column-name`: Rails quotes an index condition that is the name of a column (`where: "primary"`); `where_("primary")` sends `WHERE primary`, a syntax error | quote the condition when it is a column of the table | - |
| adapters | adapters__postgresql__postgresql_adapter__test_invalid_index, adapters__postgresql__postgresql_adapter__test_raises_warnings_when_behavior_raise | `error-connection-pool`: `Error::connection_pool` answers for `Error::Database` only; a unique violation and `Error::Warning` name no pool | keep the pool in every error of a statement | - |
| adapters | adapters__postgresql__postgresql_adapter__test_bad_connection_to_postgres_database | `missing-postgres-database`: Rails raises `ConnectionNotEstablished` when the missing database is `postgres`, the one it connects to for creating others; loco-orm answers `NoDatabase` | leave `ConnectionNotEstablished` when the name is `postgres` | - |
| adapters | adapters__postgresql__postgresql_adapter__test_reload_type_map_for_newly_defined_types | `result-enum-column-type`: `column_types` of a Rails result names the enum; `ResultSet` has no type for an enum column | an enum case in `CastType` | - |
