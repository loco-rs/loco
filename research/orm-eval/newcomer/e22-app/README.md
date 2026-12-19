# e22 test app

Every example on the new/changed docs pages runs in `tests/models/docs_examples.rs` (13 tests, all pass).

Rebuild: `loco new --name blog --db sqlite --bg async --assets none` (with `LOCO_DEV_MODE_PATH` set to the repo), then:

1. `cargo loco generate model posts title:string! content:text user:references`, same for `comments post:references body:text!` and `tags name:string^`, and `cargo loco generate migration CreateJoinTablePostsAndTags`.
2. Overwrite `src/models/{posts,comments,tags,users}.rs` and add `attachments.rs` from `src_models_*.rs.txt`; list all five in `src/models/mod.rs`.
3. Copy the three `migration_*.rs.txt` files into `src/migrations/` (drop the `migration_` prefix and the `.txt`; the timestamps must sort after the generated ones: rename them if needed) and list them in `src/migrations/mod.rs` after the join table.
4. Delete the generated `tests/models/{posts,comments,tags}.rs`, copy `tests_models_docs_examples.rs.txt` to `tests/models/docs_examples.rs`, and set `tests/models/mod.rs` to `mod docs_examples; mod users;`.
5. `cargo loco db migrate && cargo test` -> 43 passed (13 docs examples + the generated users tests).

Note: `config/test.yaml` in this app sets `DB_MAX_CONNECTIONS` default to `5` (the generated default is `1`). The `savepoints_and_joining` test needs a pool larger than one connection to show that a `db.transaction(..)` inside a transaction commits on its own.
