# Gaps, group adapters

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| adapters | `schema-cache-dump-version`: connection_adapters__schema_cache__test_cached (L79) | a schema cache dump carries no schema version that is compared with the database: `SchemaCache::load` and `Db::load_schema_cache` answer from a dump older than the last migration, where Rails ignores it with a warning (`check_schema_cache_dump_version`) | write the newest migration version into the dump, compare it on the first use, and a switch to turn the check off | - |
| adapters | `schema-cache-cast-type`: connection_adapters__schema_cache__test_yaml_dump_and_load (L102), connection_adapters__schema_cache__test_yaml_dump_and_load_with_gzip (L141), PostgreSQL | the dump holds the declared type of a column and not its type symbol, so `SchemaCache::fetch_cast_type` sends one catalog statement per column on PostgreSQL; Rails reads the type from the dump | keep the type symbol in `CachedColumn` | - |
