# Gaps, rows whose port asserted less than Rails

The ports below check what Rails checks; they stop at the gap until loco-orm has the behaviour.

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| adapters | adapters__postgresql__postgresql_rake__test_creates_database | `purge-without-encoding`: `DatabaseTasks::purge` (and `DatabaseTasks::create`) sends `CREATE DATABASE` with no `ENCODING`, so the database gets that of `template1`; Rails asks for `utf8`, as `Db::create_database` and `structure::purge` do | build the statement as `Db::create_database` does | - |
| adapters | adapters__postgresql__postgresql_rake__test_structure_dump_with_ssl_env | `structure-dump-url-ssl`: `structure::dump` drops `sslmode`, `sslcert`, `sslkey` and `sslrootcert` of the URL, so `pg_dump` connects with its default `sslmode`; Rails sets `PGSSLMODE`, `PGSSLCERT`, .. from the configuration | set the variables from the query of the URL | - |
| adapters | adapters__postgresql__postgresql_rake__test_structure_load_with_env | `psql-url-in-arguments`: `structure::load_with` hands `psql` the URL as an argument, so the process list shows the password; Rails passes `PGHOST`, `PGPORT`, `PGUSER` and `PGPASSWORD` in the environment | the environment `structure::dump` uses | - |
| adapters | adapters__postgresql__range__test_infinity_values | `float-range-infinity-bound`: an infinite bound of a float range is stored as the value `Infinity` (`[-Infinity,Infinity]`); Rails stores it as no bound (`(,)`) and reads an exclusive end | write an infinite float bound as an unbounded one | - |
| adapters | adapters__sqlite3__sqlite3_adapter__test_strict_strings_by_default | `error-connection-pool`: the error of a statement that a migration sends names no pool | keep the pool in every error of a statement | - |
| adapters | adapters__sqlite3__sqlite3_adapter__test_strict_strings_by_default_and_true_in_database_yml | `error-connection-pool`: the error of a statement that a migration sends names no pool | keep the pool in every error of a statement | - |
