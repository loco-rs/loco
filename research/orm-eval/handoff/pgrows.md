# Handoff: unit `pgrows` (branch `claude/orm-unit-pgrows`)

Code state at hand-off: **642b8991**. It holds integration
`claude/zen-cerf-rrf4oa` up to 38063501. ORM code size (F6, measured after
fmt with `find loco-orm/src loco-orm-macros/src loco-inflector/src -name '*.rs' | xargs cat | wc -l`):
143806 lines.

## What this branch adds on top of integration

1. **`AsDbError` for loco-rs errors** (`src/errors.rs`, `src/model/mod.rs`).
   `loco_rs::Error` and `ModelError` implement `loco_orm::AsDbError`, so
   `Db::transaction_with` can retry a block that returns an app error wrapping a
   retryable ORM error (serialization failure, deadlock). Any other error ends the
   block on the first attempt. Tests: `errors::as_db_error_tests` (2).
2. **Read replica in config** (`src/config/database.rs`, `src/db/mod.rs`,
   `src/tests_cfg/config.rs`). A new optional `replica_uri` key under `database:`
   is passed to `ConnectOptions::replica_url`. Reads through `db.replica()` or
   `db.connected_to(Role::Reading)` use a separate pool. Leave the key out and
   reads go to `uri`. Tests: `config::database` yaml parse test, and
   `db::replica_tests::replica_uri_opens_a_reading_pool_of_its_own`.
3. **Rustdoc examples use the `.on(&db)` form**. Terminal examples in
   loco-orm/src (model, write/*, query, raw, types) and in the
   loco-orm-macros/src generated docs no longer pass the executor as an
   argument. Rails quotes, free functions (`set_constraints(tx, ..)`) and
   fixture loaders were left alone on purpose.

## Gates on 642b8991

- fmt (`cargo +1.98 fmt --all -- --check`), `layers.py`, `banned.sh`: ok.
- loco-orm lib: 194 passed, 0 failed, 2 ignored.
- conformance on sqlite: 8872 passed, 0 failed.
- conformance on postgres (`ORM_DIALECT=postgres`, `--no-fail-fast`): 8870 passed,
  2 failed:
  - `transactions::transaction_isolation__test_repeatable_read` fails at L236:
    Rails gives "jon", loco-orm gives "emily".
  - `transactions::transaction_isolation__test_with_transaction_isolation_level_explicit_transaction`
    fails at L298: Rails gives 2, loco-orm gives 1.
- loco-rs lib (`--features postgres`): 1067 passed, 0 failed.
- loco-orm doctests: 30 passed, 0 failed.

The two postgres failures do not come from this branch. In both tests, a terminal
inside a transaction block uses the same pool, so it joins the open transaction.
The test's "other session" work then runs inside it, and the second BEGIN never
happens. The coordinator reports that another team, CORE, has a fix that gives
that work its own connection (20/20 on PG). Do not edit the test here.

## Next steps

1. Merge integration again after CORE's fix lands, then rerun postgres
   conformance with `ORM_DIALECT=postgres` and `--no-fail-fast`. The two tests
   above should pass. Do not count a run without `ORM_DIALECT=postgres` as a
   postgres result.
2. loco-rs lib tests need `--features postgres`. Without it, the postgres cache
   tests fail with "loco-orm was built without the `postgres` feature". That is
   expected and not a regression.
3. Optional follow-up: document `replica_uri` in the website config guide next
   to `uri`. Only the rustdoc yaml example mentions it so far.

Test environment: `CARGO_INCREMENTAL=0`,
`LOCO_TEST_POSTGRES_URL=postgres://orm:orm@localhost`,
`DATABASE_URL`/`ORM_PG_URL=postgres://orm:orm@localhost/orm_test`,
`ORM_PG18_URL=postgres://orm:orm@localhost:5433/orm_test`. Run cargo through
`scripts/orm/cargo.sh`, one job at a time.
