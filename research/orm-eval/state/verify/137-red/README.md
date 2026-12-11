# Verify 137 (base 5694daa05): red at V3

V0, V1 and V2 pass. V3 fails on 2 tests; every other SQLite, reversed-order, guide (483) and compile-fail probe passes.

| Test | Where | Owner | State |
|---|---|---|---|
| sqlite3_adapter writes_are_not_permitted_to_readonly_databases | conformance sqlite, sqlite-rev, loco-orm | XE | new: Loco reports its own read_only error; Rails records StatementInvalid "SQLite3::ReadOnlyException: attempt to write a readonly database" |
| ui querying_query_cache sql_key_mutation | ui | XG | probe committed without its .stderr; XG is recording it |
