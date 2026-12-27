# orm_saas

The Loco SaaS starter (`loco new`: users, JWT auth, mailer, background job, tasks) on
**loco-orm**, through loco-rs's `sqlite` and `postgres` features. It exists to exercise the
API in a realistic app and find where it is awkward.

```sh
cargo test                                                     # SQLite
ORM_PG_URL=postgres://orm:orm@localhost/orm_saas_test cargo test    # PostgreSQL
cargo clippy --all-targets -- -D warnings
cargo run -- routes
cargo run -- db migrate
cargo run -- start
```

No `migration/` crate, no `_entities/`: `src/migrations/` holds the migrations
(`loco_orm::migrations!`), `src/models/user.rs` the `#[model] User` and its finders and
state transitions, `src/models/session.rs` the session a JWT names (signing out deletes
it, and the token stops working). Handlers parse, call one or two model methods, and
render a view.
