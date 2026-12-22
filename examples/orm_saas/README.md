# orm_saas

The Loco SaaS starter (`loco new`: users, JWT auth, mailer, background job, tasks) on
**loco-orm**, through loco-rs's `sqlite` and `postgres` features. It exists to exercise the
API in a realistic app and find where it is awkward.

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -- routes
cargo run -- db migrate
cargo run -- start
```

No `migration/` crate, no `_entities/`: `src/migrations/` holds the migrations
(`loco_orm::migrations!`), `src/models/users.rs` the `#[model] User` and its finders and
state transitions. Handlers parse, call one or two model methods, and render a DTO/view.
