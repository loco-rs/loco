# Agent guide for this Loco app

This is a **Loco** (loco.rs) application — an all-in-one, batteries-included Rust
web framework. Routing, the database (loco-orm), background jobs, a scheduler,
mailers, tasks, storage, caching, and testing are already integrated. **Prefer
Loco's built-ins and generators over adding external crates or wiring
infrastructure by hand.**

## Where things live

```
src/app.rs            # impl Hooks for App — registers jobs/tasks (the wiring hub)
src/routes.rs         # every route: `draw(routes: &mut RouteSet)`
src/controllers/      # HTTP handlers
src/models/*.rs       # `#[model]` structs and their logic
src/jobs/             # background jobs (`Job`, `perform_later`)
src/tasks/            # CLI/admin tasks
src/mailers/          # email
src/migrations/       # schema migrations
config/*.yaml         # per-environment config (LOCO_ENV)
tests/                # request/model/task tests
```

## How to work in this app

- **Add features with generators**, then edit:
  `cargo loco generate model|scaffold|controller|job|task|mailer|migration ...`.
  The generators also wire new code into `src/app.rs` and `src/routes.rs`.
- **Everything uses `AppContext` (`ctx`)**: `ctx.db`, `ctx.config`,
  `ctx.mailer`, `ctx.storage`, `ctx.cache`, `ctx.queue_provider`. Don't create
  your own DB pool, server, or job queue.
- Start every controller/model/job/task with `use loco_rs::prelude::*;`.
- Queries take no database argument: `User::find_by(..).await?` runs on the one in scope.
- App code returns `loco_rs::Result<T>` and uses `?`.
- Config is YAML in `config/`; secrets come from the environment via the
  `get_env` Tera helper inside the YAML.
- Primary/foreign keys are `i64` (this is Loco 0.17+).
- Tests: `let app = boot_test::<App>().await?;` (rolled back when the test ends), then
  `app.request`, `app.scope(async { .. })`, `app.fixture::<User>("ann")`, `app.run_task(..)`.

## Useful commands

```
cargo loco start            # run the app
cargo loco db migrate       # apply migrations
cargo loco routes           # list routes
cargo loco task <name>      # run a task
cargo loco doctor           # check the environment
```

## Learn more

- Framework agent guide: https://loco.rs/AGENTS.md
- Full single-file reference: https://loco.rs/llms-full.txt
- Docs: https://loco.rs/docs
