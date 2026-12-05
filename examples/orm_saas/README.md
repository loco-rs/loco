# orm_saas

The Loco SaaS starter (`loco new`: users, JWT auth, mailer, background worker, tasks) on
**loco-orm** instead of Sea-ORM, through loco-rs's `orm` feature. It exists to find API
friction: see `research/orm-eval/coord/w6-friction.md` (rows `B*`).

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
