# Changelog

## 2.0.0 - Unreleased

### Breaking

Most entries here can need an edit in a 1.x app; a few say how something new in 2.0 behaves. The [upgrade guide](https://loco.rs/docs/extras/upgrades) has the steps. Be on 1.4 first, with every migration applied in every environment.

- **SeaORM is replaced by loco-orm**, Loco's own ORM, modelled on Rails' Active Record and reached as `loco_rs::orm`. No `sea-*` crate is left in the dependency tree. An app has to port its models, queries and migrations; there is no compatibility layer. Supported databases are SQLite and PostgreSQL; MySQL is not supported.

  | Before | After |
  |---|---|
  | `src/models/_entities/*.rs` from `cargo loco db entities`, plus an `ActiveModel` | one `#[model(crate = loco_rs::orm)]` struct per table in `src/models/<name>.rs`; `db entities` and `sea-orm-cli` are gone |
  | the `migration/` crate and its `Migrator` | `src/migrations/` in the app crate, `loco_rs::orm::migrations!(..)`, and the hook `Hooks::migrations` |
  | `loco_rs::schema::*` helpers | the schema DSL, `loco_rs::orm::migrate::prelude::*` |
  | `create_app::<Self, Migrator>(..)`, `cli::main::<App, Migrator>()` | `create_app::<Self>(..)`, `cli::main::<App>()` |
  | `ctx.db: DatabaseConnection`, passed to every query | `ctx.db: loco_rs::orm::Db`; a query runs on the database in scope, or on the one given with `.on(&db)` |
  | applied versions in `seaql_migrations` | `schema_migrations`; run `cargo loco db migrations import` once before the first `db migrate`: until then the app does not start, and the `db` commands, `task` and `scheduler` stop. If your migrator overrode `migration_table_name`, rename that table to `seaql_migrations` first. Delete the old test database: a test on it fails with `UnimportedMigrations` |
  | `Error::DB(DbErr)`, `ModelError::DbErr(..)`, `ModelError::TenantMismatch` | `Error::Orm(..)`, `ModelError::Orm(..)`; the last has no replacement |
  | `loco_rs::model::query::*` (`condition`, `ConditionBuilder`, `paginate`, `PageResponse`, ..) | query methods on the model |
  | `query::PaginationQuery` | `PaginationQuery`, from the prelude |
  | `SortDirection` | gone: match on the parameter and call `.asc()` or `.desc()` |
  | `ActiveModelBehavior` with `before_save` | `#[column(generate = ..)]` for a value set on create, or a callback; `created_at` and `updated_at` are set for you |
  | `TenantEntity`, `TenantActiveModelExt` | `TenantModel`, `TenantQueryExt` |
  | `Authenticable::find_by_api_key(db, key)`, `find_by_claims_key(db, key)` | `SessionUser` on the `User` model, see below |
  | SeaORM names from `loco_rs::prelude::*` (`Set`, `Condition`, `EntityTrait`, `ModelTrait`, `ActiveModelTrait`, `IntoActiveModel`, `QueryFilter`, `QueryOrder`, `QuerySelect`, `TransactionTrait`, ..) | gone; the prelude exports loco-orm's traits |

  What the compiler does not say, or says unclearly, while you port:

  - Migrations: keep every file name, by which the applied ones are recognised. Write out what 1.x added by itself: `created_at` and `updated_at`, references without an index and with `ON DELETE CASCADE` (`SET NULL` for `"user?"`), and the plural table name.
  - Models: a field cannot have the name of a model method (`key`, `count`, `first`, `last`, `all`, `ids`, `query`, `change`): rename it and add `#[column(name = "..")]`. A method cannot have the name of a column. A table whose name is not the struct's plural needs `table_name = ".."`. A join table needs a model with `primary_key = (.., ..)`.
  - Columns: an interval is a `loco_rs::orm::pg::PgInterval`; a `String` compiles and fails when it is read. A decimal with a scale says so, `#[column(decimal(10, 2))]`. Values are then rounded to it, and on SQLite one prints as `168.00` where 1.x gave `168`. Without the attribute, PostgreSQL still rounds the stored value, and a query for the unrounded one does not find it.
  - Keys: a UUID key stays a `Uuid`, with `#[primary_key]` and `#[column(generate = Uuid::new_v4)]`. A `belongs_to` is named after its key without `_id`: `#[belongs_to(assignee: User)]` for `assignee_id`.
  - Enums: a variant is stored as its name in `snake_case`. Where the old `string_value` is anything else, such as `"Draft"` or `"PUB"`, write it on the variant, `#[stored("PUB")]`, or the rows of 1.x cannot be read.
  - Transactions: `db.begin()`, `commit()` and `rollback()` are still there, but every statement must name the guard, `.on(&tx)`, or it fails when it runs. In `transaction(..)` no statement has to.
  - Queries: `paginate` counts pages from 1, where SeaORM's paginator counted from 0. `count()` is an `i64`, not a `u64`. A query with `.includes(..)` returns a type of its own, `post::With<(post::user,)>`.
  - Pages: `orm::Page<T>` replaces `PageResponse<T>`. It has `items`, `page`, `page_size`, `total_pages` and `total_items`, and is not `Serialize`: to keep the JSON `{"page": [..], "meta": {..}}`, send a struct of your own.
  - Responses: a `#[model]` is not `Serialize` by itself. A handler that sent a model needs a struct with the fields to send, as the generators write in `src/views/`.

- **SQLite: values written by 1.x must be converted.** 1.x stored UUIDs as 16-byte blobs, datetimes with a time zone as `2025-03-01T10:00:00+05:00`, and other datetimes and times in forms 2.0 does not write: it writes UUIDs as text and datetimes in Rails' form, `YYYY-MM-DD HH:MM:SS` in UTC, with a `.ffffff` fraction only when there is one. Unconverted, a row with a UUID fails to load, and dates and times compare and sort wrongly without an error. Back up the database, carry the migration records over, then run the conversion migration of the upgrade guide with your own tables and columns ([step 3](https://loco.rs/docs/extras/upgrades/#step-3-values-stored-by-1x-on-sqlite)). While such values are left, the app does not start, and `cargo loco task`, `scheduler` and `db seed` stop too; the message names the columns. `cargo loco db migrate`, `db status`, `db migrations import` and `cargo loco doctor` print it as a warning. It finds them by the column types 1.x declared, so check columns you made with raw SQL yourself. PostgreSQL needs no conversion.
- **Extensions built for 1.x do not work**, because they use the types of `loco-rs` 1.x. Every crate on crates.io that depends on `loco-rs` is affected. Remove it from `Cargo.toml`, or wait for its release for 2.0:

  | Crate | What to do |
  |---|---|
  | `loco-oauth2`, `loco-keycloak-auth` | use the `oauth` feature to sign people in; it doesn't check bearer tokens that Keycloak issued |
  | `loco-inertia` | use `Inertia` from the prelude |
  | `loco_shrine` | use [attachments](https://loco.rs/docs/how-to/attach-files) |
  | `loco-extras` | remove it; it was made for Loco 0.4 |
  | `opensearch-client`, `rustbasic-passport` | turn off their Loco feature and use them without it |
  | `activeadmin`, `activeadmin-loco`, `loco-admin`, `muy-loco-admin`, `vein-admin`, `reefadmin` | no replacement; they are also made for Loco 1.x with SeaORM |
  | `loco-openapi`, `rhai-loco`, `dynamic-config-loco`, `memdet-loco`, `fhir-loco`, `openehr-loco` | no replacement |
  | `loco_ransack`, `rust_llm_loco` | no replacement; they need SeaORM entities |
  | `rust_llm_cli` | no replacement; the code it writes is for 1.x: SeaORM, `Routes::new()` and `BackgroundWorker` |
  | `loco-generate-via-sql` | run it with `--kind none`; otherwise it adds `--htmx`, `--html` or `--api` to `generate scaffold`, which takes none of them now |

- A direct dependency on `sqlx` must have the version Loco uses; remove it if only SeaORM needed it.
- The minimum Rust version is 1.95, also in your Dockerfile and CI. Both stages of the Dockerfile need the same Debian: `rust:1.95.0-slim` is Debian 13 now, and what it builds does not start on `debian:bookworm-slim`. Write `FROM rust:1.95.0-slim-trixie AS builder` and `FROM debian:trixie-slim`.
- `format::json`, `format::respond_with` and `RenderBuilder::json` take a `JsonBody`, which every `Serialize` type is. No call changes; generic code of your own that passes a `T: Serialize` on compiles as before.
- Primary and foreign keys are typed: `Id<Post>`, not `i32` or `i64`. Write `Record<Post>` in a handler, as the generators do, or `Path<Id<Post>>` for the key alone (`Path<i64>` still works, with `Id::new(id)`), `Id::new(1)` to make one, and `id.into_inner()` for the number. JSON is unchanged.
- Rules that `validator` checked in `Validatable` for a model move to `#[validate(..)]` on the `#[model]` fields, with Rails' names: `length(min = 2)` is `length(minimum = 2)`, `max` is `maximum`, `equal` is `is`, `custom(function = "f")` is `custom = f`, `regex` is `format`, `required` is `presence`, `contains` and `does_not_contain` are `format(with = ..)` and `format(without = ..)`, `must_match` is `confirmation` with a `#[transient]` field `<name>_confirmation`, and `code` is gone. The default messages and codes are Rails' too, and the messages are in `errors` of `ModelError::Validation`, not in its text. A 1.x snapshot of a failed validation changes from `Err(Custom("{..}"))` to `Err(Validation(ValidationErrors { .. }))`: review it and accept it. `length`, `range`, `numericality`, `comparison`, `inclusion` and `format` refuse a `NULL`, where `validator` skipped a `None`: add `allow_nil` on a column that may be empty. A params struct that derives `validator::Validate` keeps `validator`'s names.
- A failed validation answers `422 {"error", "description", "errors": {field: [messages]}}`. In 1.x it was `400 {"errors": {field: [{code, message}]}}`. Adapt the clients, or set `errors: { validation_response: bad_request }` to keep the old answer. In that one, `params` shows `[FILTERED]` for the value of a field that `logger.filter_parameters` names, and for two fields that had to match.
- A body that cannot be read answers with an error that fits the status: `payload_too_large` for `413`, `unsupported_media_type` for `415` and `unprocessable_entity` for `422`, each with a `description`. All three were `{"error":"Bad Request"}`, which only `400` still is. A query, path or form that an axum extractor refuses answers in this JSON shape too, on every route drawn in `src/routes.rs`; it was plain text that could repeat what was sent. `Valid<Query<T>>` does the same, with the new `Error::AxumQueryRejection`.
- The extractors `auth::JWT`, `auth::JWTWithUser` and `auth::ApiToken` and the trait `Authenticable` are gone. A handler takes `CurrentUser<User>`, `auth.strategies: [session, jwt, api_key]` says which credentials count, and `impl SessionUser for User` finds the user. **Without `auth.strategies` only the session cookie counts**, so an app that takes tokens or API keys must set it. It holds for the whole app: a route that must accept only API keys needs a check of its own. `SessionId` is the session to end at sign-out.
- `Hooks::middlewares`, `MiddlewareStackExt` and `default_middleware_stack` are gone. Change the default stack in `Hooks::middleware(stack)`, outermost layer first; `default_stack(&ctx)` returns it. The hook gets no `ctx`: add a layer that needs it in `Hooks::after_routes(router, ctx)`.
- `cargo loco db down` is gone: use `cargo loco db rollback`. `cargo loco db reset` also seeds, as in Rails (`--no-seed` leaves it out), and on PostgreSQL also drops views, functions and sequences. `cargo loco doctor --production` is `cargo loco doctor --environment production`.
- Generated code follows Rails' names: a model is in `src/models/post.rs`, its migration is `create_posts`, a mailer is `UserMailer` with templates in `assets/views/user_mailer/`.
- `generate controller` and `generate scaffold` write actions that require sign-in when the app has a `User` model; `--no-auth` leaves it out, and an app with the sign-in of a 1.x starter needs it. `--auth`, `--api`, `--html` and `--htmx` are gone: the scaffold writes HTML pages in an app with a view engine, Inertia pages in an Inertia app, and JSON in any other.
- `generate controller` writes only the actions you name: no `index` unless you ask for it. In an app that renders HTML or Inertia pages they are pages, at `/pages/about` and not under `/api`, with a template or component each. The templates to override are `controller/{api,html,html_view,inertia,inertia_page,test}`.
- Generated list endpoints answer `{"results": [..], "pagination": {..}}` (`Pager`), in place of the starter's own `Page`.
- `#[debug_handler]` no longer finds the state of a handler that takes no `State(ctx)`, which is common now that queries need no `ctx.db`: write `#[debug_handler(state = AppContext)]`.
- In `Hooks::truncate` and `Hooks::seed`, `db::truncate_table(&ctx.db, users::Entity)` is `db::truncate::<User>(&ctx.db)`, and `db::seed::<users::ActiveModel>(&ctx.db, "path")` is `db::seed::<User>(&ctx.db, &base.join("users.yaml"))`, which takes a `&Path`.
- Other public items that are gone or changed:

  | Before | After |
  |---|---|
  | `db::dump::<users::ActiveModel>(&ctx.db, "path")` | `db::dump::<User>(&ctx.db, &base.join("users.yaml"))`; the model needs `Deserialize`, not `Serialize` |
  | `db::get_tables(&db)` | `db.schema().tables()` |
  | `db::reset_autoincrement(..)` | `db.reset_key_sequence::<User>()` |
  | `db::verify_access(&db)` | gone: it only asked PostgreSQL whether the user owns a table, so it failed for a user with granted rights and for an empty database. `cargo loco doctor` says which tables the user may not read; in code, run a query on the table you need |
  | `db::{entities, dump_tables, run_app_seed, run_app_dump}` | gone |
  | `db::dump_schema(&ctx, file)` | `db::dump_schema(&db)`, which returns a `SchemaDump`; `render()` gives the text |
  | `db::{connect, converge, migrate, down, reset, status}`, `boot::run_db` with a `Migrator` type | the app's type where there was a `Migrator`, `db::migrate::<App>(&db)`; `Db` in place of `DatabaseConnection`; `connect` also takes the app's `Clock` |
  | `boot::RunDbCommand::{Down(u32), Entities, Seed { dump_tables, .. }}` | `Down(Option<u32>)`; `Entities` and `dump_tables` are gone |
  | `AppContext::builder(env, db, ..)`, `cache::drivers::db::new(..)`, `cache::create_cache_provider_with_db(..)` | the same, with a `Db` |
  | `db::MultiDb`: `get(name)` and the field `db` give a `DatabaseConnection` | they give a `Db` |
  | `tests_cfg::controllers`, `tests_cfg::db::{test_db, Migrator, get_value}` (feature `testing-core`) | gone: they were Loco's own test fixtures |
  | `TeraView::tera` with `embedded-assets`: `tera::Tera` | `Arc<tera::Tera>`; to change the instance, use `TeraView::build_with_post_process` |
  | `ErrorDetail { errors: Some(value), .. }` | `Some(Box::new(value))` |
  | `CacheError::Database(DbErr)` | holds a `loco_rs::orm::Error` |
  | `validation::{into_db_error, ModelValidationMessage}` | gone; a failed save returns `ModelError::Validation` |
  | `MailerWorker`, `MultiMailerWorker`, `NotificationWorker` | `Job`s without fields, which Loco registers; `build(ctx)` is gone |
  | `doctor::check_seaorm_cli`, `doctor::Resource::SeaOrmCLI`, the module `cargo_config` | gone |
  | `db::EXTRACT_DB_NAME` | `db::extract_db_name(uri)` |
  | `Box<dyn Task>` | not possible: `Task::run` is an `async fn`. Register the type in `Hooks::tasks` |
  | a `match` over `boot::RunDbCommand` or `logger::Format` | both have new variants |
  | `bgworker::{pg, sqlt, redis}::JobRegistry::run` | takes one more argument, the id of the worker process, or `None` |
  | `controller::monitoring::routes()` | gone: every app has the health checks |
  | `testing::request::boot_test` | the same function in `testing::prelude` |
  | a `Config` built in code | new fields, such as `errors`, `server.hosts` and `logger.filter_parameters` |
  | `config::SmtpMailer { secure: true, .. }` | `secure: None` and `tls: Some(MailerTls::Starttls)` |
  | `ValidatorTrait` in `loco_rs::prelude` | `use loco_rs::validation::ValidatorTrait;`, to implement it by hand. With it in the prelude, `#[validate(nested)]` did not compile |
  | `scheduler::Error::InvalidCronSyntax { cron, error }` | has the name of the `job` too |
  | `mailer::MultiEmail`, `middleware::static_assets::StaticAssets` and `bgworker::Job` built in code | new fields: `extra_headers`; `cache_control`; `attempts`, `error_message` and `backtrace` |
- What an app names itself: every model in `Hooks::models` (`doctor`, `describe`, fixtures and the console know only those), the queries it reuses and chains as `#[scope]` functions of a `#[scopes] impl Post`, and in `impl SessionUser for User` how a sign-in finds its user. Generators write the first and the last; [`examples/golden_blog`](https://github.com/loco-rs/loco/tree/master/examples/golden_blog) shows them in a small app.
- `Hooks` and `Task` are plain async traits: delete `#[async_trait]` from `impl Hooks for App` and from every `impl Task`. The other traits (`Initializer`, `Mailer`, `SessionUser`, ..) keep it. The CI file of a 1.x app runs clippy with `-W clippy::pedantic`, which finds new things in such functions and in handlers that are now `pub`; the upgrade guide has the `allow` lines.
- `cargo loco db prepare`, which the new Dockerfile runs at each start, also runs `Hooks::seed` when the database had no tables. The seeds of a 1.x starter are users with a known password: return early from `seed` in production unless you replaced them.
- `Hooks::register_tasks` is now `Hooks::tasks`. `Hooks::dump` no longer writes every table by default: it returns an error until the app overrides it. `cargo loco db seed --dump-tables` is gone (`--dump` calls `Hooks::dump`).
- `cargo loco db schema` writes Rust to `db/schema.rs`, not `schema_dump.json`. The file compiles in the app as it is and names the migrations it holds in `s.versions([..])` and the release it was written for. What the schema DSL has no word for, such as sequences, functions, triggers, domains and composite types, is in it as SQL; what the dump cannot write, such as privileges and `UNLOGGED`, is printed by name.
- `Routes`, `AppRoutes`, `ListRoutes` and the `routes()` function of each controller are gone. To upgrade, add `src/routes.rs` with `pub fn draw(routes: &mut RouteSet)` (the generators write into it), declare it in `lib.rs`, make the handlers `pub`, and change `Hooks::routes`:

  | Before | After |
  |---|---|
  | `fn routes(_ctx: &AppContext) -> AppRoutes` | `fn routes(routes: &mut RouteSet) { routes::draw(routes); }` |
  | `AppRoutes::with_default_routes().add_route(controllers::posts::routes())` | the routes themselves, in `draw` |
  | `Routes::new().prefix("posts").add("/", get(index))` | `routes.get("/posts", controllers::posts::index)`, or `routes.resources(resources!(controllers::posts))` |
  | `Routes::layer(..)` | `routes.scope("/posts", \|posts\| { posts.layer(..); .. })` |
  | `.add_route(oauth::routes::<OAuth>())` | `oauth::routes::<OAuth>(routes)` |
  | `list_endpoints::<App>(&ctx)` | `boot::drawn_routes::<App>()` |
  | `AppRoutes::to_router(ctx, router)` in tests | `boot::build_router::<App>(routes, ctx, Router::new())` |

  `cargo loco doctor --wiring` no longer looks for a controller's `routes()`.
- `BackgroundWorker`, `Hooks::connect_workers` and `cargo loco generate worker` are gone. `Job`, registered in `Hooks::jobs` and written by `cargo loco generate job`, is the one way to run background work, and takes over what only the old trait had:

  | Before | After |
  |---|---|
  | `impl BackgroundWorker<Args> for DownloadWorker` with `build(ctx)` | `impl Job for DownloadJob` with `type Args = Json<Args>` (or a model); `perform` receives `ctx` |
  | `queue.register(DownloadWorker::build(ctx)).await?` in `connect_workers` | `jobs.register::<DownloadJob>()` in `Hooks::jobs` |
  | `DownloadWorker::perform_later(&ctx, args)` | `DownloadJob::perform_later(&ctx, &Json(args))` |
  | `perform_later_with_priority(&ctx, args, Some(50))` | `DownloadJob::set().priority(50).perform_later(&ctx, &args)` |
  | `perform_later_unique(&ctx, args, key)` | `set().unique(key)` |
  | `queue.register_with_retry_policy(worker, RetryPolicy { max_retries, backoff })` | `fn max_retries() -> u32` and `fn retry_backoff() -> Duration` of the job |
  | `perform_all_later(&ctx, vec)` | `DownloadJob::perform_all_later(&ctx, &args)` |
  | `perform_all_later_with_priority(&ctx, vec)` | `set().priority_by(\|args\| ..).perform_all_later(&ctx, &args)` |
  | `fn queue() -> Option<String>`, `fn tags() -> Vec<String>` | `fn queue() -> Option<&'static str>`, `fn tags() -> &'static [&'static str]`; `set().queue(name)` for a name known at run time |
  | `fn class_name() -> String` | `fn job_name() -> &'static str` |
  | `cargo loco generate worker download` | `cargo loco generate job download` |

  Jobs queued by a 1.x app still run when a registered `Job` has their name (return the old one from `job_name()`) and its arguments decode. Any other fails with the reason in its last error, and `cargo loco jobs retry` runs it again.
- The seed files of `cargo loco db seed` live in `db/seeds/`, as in Rails, not `src/fixtures/`. YAML files left in the old folder make `db seed` fail and name the new one. To upgrade, `mkdir -p db && git mv src/fixtures db/seeds`.
- Test data is in `tests/fixtures/<table>.yml`, one named row per key, and every test starts with it loaded. The testing helper `seed::<App>(&ctx)` is gone: delete its calls and turn each list in `src/fixtures/*.yaml` that your tests need into named rows. The upgrade guide has a command for it. The ids of new rows go on counting from one run to the next: filter them out of snapshots.
- The deprecated extractors are gone:

  | Before | After |
  |---|---|
  | `JsonValidate<T>`, `JsonValidateWithMessage<T>` | `Valid<Json<T>>` |
  | `FormValidate<T>`, `FormValidateWithMessage<T>` | `Valid<Form<T>>` |
  | `QueryValidate<T>`, `QueryValidateWithMessage<T>` | `Valid<Query<T>>` |
  | `SharedStore<T>` as a handler argument | `Service<T>` |
  | `extract_jwt_from_request_parts`, `extract_token`, `extract_token_from_header`, `extract_token_from_cookie`, `extract_token_from_query` | `MaybeCurrentUser<T>` |
  | `auth::get_jwt_from_config(ctx)` | `ctx.config.auth.as_ref().and_then(\|auth\| auth.jwt.as_ref())` |

  A multipart form over the body limit is a `413`, and `?` on `next_field()` and `bytes()` keeps it: drop a `.map_err(|e| Error::BadRequest(..))`, which makes it a `400`.

  A failed validation always names the fields; the variants without `WithMessage` answered a bare `400`.
- `Mailer::mail(ctx, &email)` is now `Mailer::deliver_email(ctx, &email)`; `mail(action, locals)` starts a message from a template. `AppContext::mailer` is an `EmailSender`, no longer an `Option`.
- The fields of `AppContext` are shared by its clones, so cloning it no longer copies the config. A field can no longer be moved out: write `ctx.config.clone()`. Reading `ctx.config` and setting `ctx.config.server.port` work as before, and setting a field still changes that context alone. Two fields of one `mut ctx` cannot be borrowed at once when either borrow is mutable. The fields are in the new `app::Components`, which `AppContext` derefs to.
- Cargo features: the default set is `sqlite`, `auth`, `mailer`, `cli`, so an app on PostgreSQL that relied on the defaults must add `postgres`. `testing` no longer includes the HTML assertions (`loco_rs::testing::selector`: `assert_css_*`, `assert_attribute_exists`, `assert_attribute_eq`, `assert_count`, `assert_link`, `select`); add `testing-html`. The other former names (`with-db`, `db-sqlite`, `worker_redis`, `auth_session`, ..) are deprecated and will be removed in 3.0; the [feature flags page](https://loco.rs/docs/reference/feature-flags) maps each to its new name.
- Test helpers: `boot_test::<App>().await?` returns a `TestApp`, not a `BootResult`, and runs the test in a transaction that is rolled back when the test ends. Model queries of the test go inside `app.scope(async { .. }).await`. `boot_test_with_create_db`, `boot_test_unique_port`, `request_with_create_db`, `request_config_with_create_db` and `BootResultWrapper` are gone; `boot_test::<App>().isolated().await?` gives a test its own database. In the shared one, work the test spawns runs in its transaction too, `begin()` opens a savepoint, an isolation level is checked and then ignored, and named databases and read replicas are rolled back as well.
- `cli::main` reports a failure itself and exits the process with its status, so code after `cli::main(..).await` does not run on error. `boot::list_middlewares` returns a `Result`.
- `cargo loco routes` prints Rails' table and `cargo loco middleware` lists the layers outermost first, so scripts that read either need changing.
- The `method_override` middleware is on by default: a form `POST` with a `_method` field is routed as that verb.
- In production, commands that change something (`db`, `jobs`, `task <name>`, `runner`, `credentials edit`, `scheduler --config`) need `--write`, a non-empty `LOCO_ACTOR` and an audit file they can write: `log/audit.jsonl`, or the one `LOCO_AUDIT_LOG` names. A refused command exits with status 3, and so does a console that refused a line, also after `reload()`. Jobs the scheduler runs are recorded too, shell jobs included, and so are the migrations that `cargo loco start` applies. `cargo playground` needs `-- --write` there too, and commands that only read, such as `db status` and `doctor`, start the app in the read-only session of `eval`: they exit with status 3 when `Hooks::after_context` writes something.
- **The same holds for a production database, whatever the environment is called.** `cargo loco -e development db rollback` with `DATABASE_URL` on production needs `--write` and `LOCO_ACTOR` and is recorded, and so do the other commands that change something; `console` is read-only there. The mark is `production` in `ar_internal_metadata`, which `db migrate` in production writes, now also in the queue's own database, and which a run in another environment no longer changes. `start` with `auto_migrate` in another environment stops instead of migrating such a database. A database from 1.x has no mark until its first `db migrate` in production; before that it is guarded only when `LOCO_ENV` says production. For a copy of production, run `DISABLE_DATABASE_ENVIRONMENT_CHECK=1 cargo loco db migrate` once.
- A read-only `eval` or `console` refuses requests other than `GET`, `HEAD` and `OPTIONS`. In it, the queue, cache, storage and database connections that the app makes with Loco's own functions refuse writes too, also in `Hooks::after_context`.
- A job whose worker died is run again, by default, so a job may run twice; after 3 recoveries it is marked failed. A worker stops on `SIGTERM` and puts the jobs still running back in the queue.
- `perform_later` and `deliver_later` inside `transaction(..)` reach the queue after the commit, and a rollback drops them. Code that waits for such a job inside the block waits forever.
- `PgQueue`, `SqliteQueue`, `RunOpts` and the queue configs have new fields. After upgrading, run `cargo loco jobs requeue` once every old worker has stopped and before a worker of 2.0 starts: it also takes the jobs that a live worker is running, which then run twice.
- The hex signature of Loco's own webhooks must be lower case, as Loco writes it. The webhook extractor refuses `+` in hex.
- The password reset mail that `loco new` and `generate authentication` write is sent by a job that carries the address, so the queue never holds the token.
- `perform_later` of a job that `Hooks::jobs` does not list is an error in every worker mode, also when another app's worker runs the job.
- In production an app answers only for the host in `server.host` unless `server.hosts` says otherwise; other hosts get `403`, except on the health checks (`/up`, `/_ping`, `/_health`, `/_readiness`). `hosts: ["*"]` accepts any, with a warning at start. Production does not start with `hosts: []`, or without a list when `server.host` names no single public host (`https://*` does not). An entry that lets in everyone, such as `0.0.0.0/0` or `.org`, logs a warning.
- In development without `server.hosts` an app answers only for `localhost`, names under `.localhost` and `.test`, IP addresses and the host in `server.host`, as in Rails. Another name, such as a container's or a tunnel's, gets a `403` page with the line to write in `config/development.yaml`; `hosts: ["*"]` accepts any.
- An unknown configuration key is an error, in every environment. It names the key, its path and the closest valid name, and says what to do about a key that 1.x had, such as `limit_payload.enable`, which nothing read: delete it. Before, a typo such as `forgery_protecton:` was ignored. A key that needs a cargo feature the app does not enable is refused too. `settings:` stays free-form.
- Production does not start with an unsafe `auth.session.secret` or `auth.jwt.secret`: missing, shorter than 32 characters, a common placeholder such as `changeme` or `TODO`, characters in order, Loco's development secret, or one that `development.yaml` or `test.yaml` holds. The same goes for the base64 of such a text. A placeholder as a webhook secret, an OAuth `client_secret` or `notifications.webhook.secret` is refused too. The session secret is required, also in an app that only uses JWT. Generate one with `openssl rand -hex 64`.
- Production does not start with a short or placeholder encryption key either: `active_record_encryption.primary_key` and `deterministic_key` in the credentials, or `LOCO_MASTER_KEY`. An unknown key under `active_record_encryption`, or a misspelling of that name, stops the app in every environment
- PostgreSQL connections use `intervalstyle = iso_8601`, as in Rails: raw SQL that casts an interval to text answers `P2DT3H`, where 1.x answered `2 days 03:00:00`.
- New apps, and the PostgreSQL and SQLite queues, wait 5 seconds for a database connection and close one that was idle for 5 minutes, as in Rails. Both were 500 ms. Set `connect_timeout` and `idle_timeout` to choose other values.
- Production does not start with an `auth.jwt.secret` that is not valid base64. Before, the app started and every sign-in answered `500`.
- A `NOT NULL` column left unset fails validation with `can't be blank`. If the database has a default for it, mark the field `#[column(default)]`, or every create that relied on the default fails.
- An enum with `DeriveActiveEnum` becomes a `#[db_enum]`, and its JSON is now the stored text (`"draft"`), where 1.x wrote the variant's name (`"Draft"`). `#[serde(rename_all = "PascalCase")]` keeps the old one. A fixture in `tests/fixtures/` always holds the stored text.
- `contains`, `starts_with` and `ends_with` tell upper from lower case on SQLite too, so a search there may find fewer rows; `ilike("%a%")` ignores case. `%` in the value is no wildcard.
- A `serde_json::Value` keeps the order of its keys, where 1.x sorted them: responses made with `json!` and snapshots change.
- A write with a value the database cannot give back unchanged is refused with `orm::Error::UnstorableValue`, a `400` in a response.
- **PostgreSQL behind PgBouncer** in transaction mode needs `max_prepared_statements` above 0 in PgBouncer's own config, or 2.0 does not connect. One in session mode needs `session_pooler: true`, in `database` and in `queue`. See [Behind PgBouncer](https://loco.rs/docs/how-to/deploy#behind-pgbouncer).
- `/posts/` answers as `/posts`. Remove an axum route `/posts/` of your own that is merged beside a drawn `/posts`: axum refuses the two together, and the app does not start.
- A mistake in the routes, such as a constraint on a parameter the path lacks, stops the boot.
- The request line in production has the count and time of the SQL statements, not their text; `RUST_LOG=info,loco_rs::sql=debug` logs them.
- The log events `controller_error`, `server_panic` and `response failed` are gone where the log has a request line. An alert on them must look at `status` in the lines whose `event` is `request`.
- The `Debug` output of a model shows `[FILTERED]` for the columns that `logger.filter_parameters` names.
- The `cors` middleware has no default for `allow_origins`: enabled without it, the app does not start. Write `allow_origins: ["*"]` to allow any site.
- `url_for`, mail links and OAuth callbacks use `server.host` as written, and add `server.port` only to a plain-http loopback host such as `http://localhost`. An app reached directly at another host, such as `http://10.0.0.5:5150`, must put the port in `server.host`.
- Every log line is filtered, by default with Rails' list (`passw`, `email`, `secret`, `token`, `_key`, ...), `card_number` and `apikey`. Set `logger.filter_parameters` to change it. The filtered params, `Authorization` and `Cookie` headers of a request and the credentials the app read are hidden wherever their value appears, in every log format, on the development error page and in error reports, also when a `spawn_blocking` closure writes them while the request runs. A layer from `Hooks::log_layers` gets the lines unfiltered. The error of a body that cannot be read is filtered too; when a filtered value is too long to look for, the error's text is left out. Strings and numbers written into raw SQL are hidden as well. `sqlx`'s own statement log is off.
- `loco_rs::prelude::*` now exports more common names: `Clock`, `clock`, `Service`, `Settings`, `path`, `header`, `StatusCode`, `Valid`, `Invalid`, `Rules`, `Record`, `Mail`, `Flash`, `Inertia`, `Id`, `Db`, `select`, `sql` and others. An app that glob-imports the prelude and defines or imports its own item of such a name must name one explicitly. Gone from it, besides the SeaORM names: `DateTimeUtc` and `DateTimeWithTimeZone` (use `Timestamp`), `query` and `model`.
- `errors.pages` defaults to `true`. An app that already ships `assets/views/errors/<status>.html` now has those pages rendered for browser requests that hit an error; set `errors.pages: false` to keep JSON only. While the `fallback` middleware is on (the default outside production) it answers unmatched URLs with its own page, so `errors/404.html` shows only for a `404` a handler returns; disable `fallback` to use it for unmatched URLs.
- Scaffolded 404 bodies are now the framework's `{error, description}`.
- A `.env` file in the app directory now affects config rendering outside production (the real environment still wins). Scaffolded React forms need the starter's updated `frontend/src/api/client.ts` (`ApiClientError.errors`) in existing SPA apps.
- `database.client_timeout` gives up a PostgreSQL server that says nothing, after that many milliseconds. It is off by default: without it a request in flight waits until TCP gives up.
- When the database refuses connections or its host is not found, requests and `/_readiness` fail at once instead of after `connect_timeout`, with `orm::Error::ConnectionNotEstablished`, which names the server, the database and the reason. Starting an app still waits for its database.
- A request can ask for at most 100 rows per page (`server.max_page_size`); a larger `page_size` is lowered to that. Use `PaginationUpTo<1000>` where an endpoint may return more.
- On `SIGTERM`, requests and running jobs have `shutdown_timeout` (25 seconds) to finish. What is cut off is logged, and unfinished jobs go back to the queue. `docker stop` waits only 10 seconds: raise that time, or lower the setting.
- `server.timeouts` closes slow connections: 30 seconds for the headers and between parts of the body, 60 for writing, 65 when idle.
- `app::serve_router` takes the `AppContext`, and the queues' `create_provider` take the shutdown timeout. HTTP/2 without TLS is behind the new `http2` feature, off by default.
- `CookieOptions::from_config` also takes the environment. Cookies are `Secure` in production unless the config turns it off.
- `redirect` percent-encodes characters that are not ASCII.
- Sending a mail over SMTP has a time limit, 60 seconds plus 1 for every 100 kB. A mail server that never answered used to hang the job.
- Finished jobs on Redis expire: completed and cancelled ones after a day, failed ones after 180 days. They were kept forever, so Redis grew with every job. `queue.retention` changes the times, and `null` keeps a status forever. The jobs 1.x left expire too. `config::RedisQueueConfig` and `bgworker::redis::RunOpts` have the new field `retention`, and `bgworker::redis::cancel_jobs_by_name` takes it. The Redis queue needs Redis 5 or later.
- `logger.file_appender.level` is the level of the log files. The lines followed `logger.level` whatever it said, so a file may now get fewer or more of them.
- With `embedded-assets` the `static` middleware serves the files of `folder.path` under `folder.uri`, as it does from disk. It ignored `folder.path` and found no file under a `folder.uri` other than `/static`; with `/` it served all of `assets/`.
- With `BackgroundAsync` at most `workers.max_concurrent_jobs` jobs run at once in a process, five for each processor by default, and the others wait in the order they were queued. There was no limit, so a burst of jobs could take every database connection. `config::Workers` has the new field `max_concurrent_jobs`.
- With `BackgroundAsync` a process that ends waits up to `shutdown_timeout` for its jobs that are due and logs `job lost` for the rest. A job that panics is logged as failed.
- A worker of 1.x that shares a queue with 2.0 no longer takes the jobs 2.0 queued, which it failed, or completed without their arguments. The queue tables store a waiting job as `ready` and a running one as `running` in place of `queued` and `processing`, and Redis keeps them under `ready:<queue>` and `running:<queue>`. 2.0 still runs what 1.x queued, and `cargo loco jobs` prints the same names as before. Change your own SQL that reads the `status` column. Never run 1.x and 2.0 on one SQLite file at the same time. To go back to 1.x, let 2.0 empty the queue first; the upgrade guide has the steps.
- A job run that fails, by an error or a panic, logs one `Job failed` line at `ERROR` with the job's name, id, attempt and request id, and is reported to `ctx.errors` as unhandled, as in Rails. It used to log at `DEBUG` only and was never reported. A run that will be retried counts too. `QueueProvider` has a new method for this, `report_failures_to`, which does nothing by default. `Job::attempts` is now right on the Postgres and SQLite queues while a job runs.
- A job keeps the id of the request that queued it: on the lines the job logs (the `perform.job` span is now always on), in `cargo loco jobs show` and `jobs list --json`, on the jobs dashboard, and, with `database.query_log_request_id: true`, as `request_id` in the SQL comments of `database.query_log_tags`, which a request's own statements get too. With that id on, the database keeps no prepared statements.
- `Error::CustomError` prints its code and description, or its status. It printed nothing, so the log said `error=""`.
- The generated sign-in stores argon2id digests, takes the same time for every refusal, and mails reset links from a job. Bcrypt and argon2id digests both verify, and are upgraded at sign-in to what the model uses.
- **`db reset`, `db truncate`, `db seed --reset` and the new `db drop` and `db schema load` read which environment the database belongs to**, as in Rails, and refuse one that was last migrated in another environment, in production, or that has migrations and does not say. `db migrate` records it. `dangerously_recreate` and `dangerously_truncate` refuse a database of another environment. `DISABLE_DATABASE_ENVIRONMENT_CHECK=1` turns the check off; `db drop` and `db schema load` never run in production.
- **Rails' default security headers are sent in every environment**, unless `secure_headers` says otherwise: `X-Frame-Options`, `X-Content-Type-Options`, `X-Permitted-Cross-Domain-Policies`, `Referrer-Policy` and `X-XSS-Protection: 0`. They are the new preset `rails`. A `secure_headers` block without `enable` is on, override names match in any case, and the `github` preset has a `Referrer-Policy`. The `config/production.yaml` of a new app adds HSTS, as Rails' `force_ssl` does; [add it to yours](https://loco.rs/docs/how-to/deploy#security-headers). The answers of `fallback` and `forgery_protection` have the headers too.
- **`forgery_protection` is on when `auth.session` is configured**, and whenever its block is written without `enable: false`. Posts from a front end on another origin, also those with a JWT, get a `403` until you list that origin in `server.middlewares.forgery_protection.trusted_origins`.
- `server.middlewares.forgery_protection.exempt` refuses an entry that is empty, is only `/`, or does not start with `/`, and the app does not start. An empty entry or `/` turned the check off for every path; to do that, write `enable: false`.
- Development writes its request log to `log/development.jsonl`. Add `/log/` to `.gitignore`.
- `.claude/skills/loco/`, `.agents/skills/loco/` and `AGENTS.md` of a 1.x app teach coding agents SeaORM. Replace them with those of a new 2.0 app, and run `cargo loco skills`.
- With `logger.format: json`, `start` and the `db` commands that change a database print log lines in place of the banner and the plain `== .. migrated` lines. A script that looks for those must read `fields.message`.
- A request that the most specific path has no route for (another verb, or a constraint that refuses it) goes to the next route that matches, as in Rails: with `POST /v/search` and `GET /v/{id}`, `GET /v/search` shows `search`. 1.x answered `405`.
- The PostgreSQL queue's own pool has at most 10 connections by default (`queue.max_connections`), 20 before. They are on top of `database.max_connections`. Any number of workers shares them, as a job holds none while it runs.
- The `static` middleware answers `404` for a missing file, with the `fallback` page. An `index.html` fallback still gives `200` for paths without a file extension.
- A name in `secure_headers.overrides` that looks like a known security header but is not one, a misspelled OAuth parameter in `authorize_params`, and an OAuth provider that is not `github` or `google` and has no `strategy` stop the start.

### Added

- `/_readiness` answers with the state and the time of each part: `{"ok":true,"checks":{"database":{"ok":true,"latency_ms":0.3}}}`, with `queue` and `cache` when the app has them. `ok` and the status codes are as before, and the reason of a failure is only in the log.
- `routes.resolve::<Post, _>(posts::show)` links a model to its route, as Rails' `resolve`, so `ctx.routes.path_for(&post)` finds it.
- `db::SelectDatabase` runs the `GET` and `HEAD` requests on the read replica and the others on the primary (Rails' `DatabaseSelector` middleware). A browser reads its own write from the primary for a time you choose.
- Connections: `Error::binds()` answers the values sent with a statement that failed; `Display`, `Debug` and the log do not show them. `Error::connection_pool()` names the pool of any error of a statement. `DatabaseConfigs::with_urls` lays `<NAME>_DATABASE_URL` over each database of an environment, and `named_url` adds one given as a URL. `SchemaCache::write_to` writes what a cache holds. `Db::canceller` returns a `Canceller` that stops the statements a `Db` is running. `Db::on_statement_when(wants, hook)` is `Db::on_statement` for a subscriber that only sometimes needs a statement's values and the line that called it: while `wants` says no, they are not copied. `Connection::raw_connection` makes the transactions of one connection eager until it is given back.
- PostgreSQL: a statement whose caller is gone is cancelled. `pg::columns_for_distinct_by` takes typed order terms, and `InfinitableZoned` is a time-zone-aware column that can hold `infinity`.
- Queries: `load_keyed` and `Query::keyed` give rows their cache key, also with loaded associations. `Query::merge` takes a `readonly()` query and gives a readonly one, a grouped query has `merge` too, and `unlocked()` takes the lock off. `in_batches().record_count()` and `.batch_count()` are Rails' `find_each.size` and `find_in_batches.size`. `select_partial(..).find_many(keys)` reads partial records by key, and `Composed::matches_any(&values)` writes one `IN` list for a value held in one column. `count` of a query that selects one column leaves out its `NULL`s, as in Rails, and `size` counts them. A list of values may be longer than the driver's bind limit. A column constant (`Post::title`) has the visibility of its field, so another module cannot name the column of a private one (`E0624`).
- Associations: `post.assoc(Post::comments).size()`, `is_empty()`, `any()` and `has_none()` read an active `counter_cache` without a statement, as in Rails, and count the rows once something was written through that proxy. `delete_ids` is Rails' `post.tags.delete(1, 2)`: on a many-to-many the join rows go without the targets being read. `owner.assoc(Owner::badge).build_replacing(..)` is `build_badge` on a stored owner, which takes the stored record out first. `proxy_association` and `owner` are on every many-to-many proxy, and `Graph::through_parent` takes a relation with a `source_type`. A relation without `inverse_of` has the inverse Rails finds; `inverse_of = false` turns it off.
- Graphs: `Destroyed(record)` attaches a record you destroyed and still hold; it is neither validated nor saved. `orm::set_index_nested_attribute_errors(true)` indexes the errors of every collection (Rails' `ActiveRecord.index_nested_attribute_errors`). `Graph::set` sets a column after the attachments; a foreign key that names another record drops the parent attached under it. `Attached::key_text()` answers the key of an attached stored record too.
- `error.relation::<Post>()` is the query that `sole` found several rows for (Rails' `SoleRecordExceeded#record`).
- PostgreSQL: when a value bound in raw SQL has another type than the column, the error says how to cast it.
- The report of a `deprecated` association names the line that used it, and lists the callers with `DeprecatedAssociations::backtrace(true)`.
- Callbacks that get the database: `validate_in` and `after_validation_in` of `Callbacks`, for a rule that needs a query, and `before_add_in`, `after_add_in`, `before_remove_in` and `after_remove_in` of a `has_many` or a many-to-many.
- `size(..)` and `presence` on a `has_many` are checked by every save, as in Rails: create an owner and the children the rule asks for together in a `Graph`. Creating through an association of an unsaved owner returns `orm::Error::OwnerNotSaved`.
- Strict loading: reading the rows of an association from a strict record returns `orm::Error::StrictLoading`. `count`, `sum`, `exists`, `find` and a query built on the association run, as in Rails.
- `DatabaseTasks::drop_current_checked` and its siblings check the environment of every database before they change one; `ConnectOptions::environment` names it. `create_all_with` and `drop_all_with` use the registered adapter tasks. `ConnectOptions::ledger_table` and `internal_metadata` name the migration tables to a process that runs no migrator, when they are not the default ones.
- `update_cascading(Order::book, [&mut book])`: `cascade(..)` and `update()`, with the new key set in the children you hold as well. `update_columns_touching(Stamps::now())` is Rails' `update_columns(.., touch: true)`, with `Stamps::at(time)` and `.and(column)` for its other forms.
- A write that would change a `#[column(readonly)]` column of a stored record returns `orm::Error::ReadonlyAttribute`, as in Rails. A value the database cannot give back unchanged is refused before the write with `orm::Error::UnstorableValue` (`400` in a response), such as a decimal with more digits than SQLite keeps, or JSON nested too deep. A `decimal(p, s)` field is rounded to its scale when it is assigned. `#[model(lock_optimistically = false)]` makes the `#[lock_version]` column a plain one.
- `dependent = destroy_async` on a `has_many` with `through`, on `belongs_to` and on a polymorphic `belongs_to`; `#[model(destroy_async_batch_size = n)]`; `ensuring_owner_was` on all of them. A job whose owner still exists fails with `orm::Error::OwnerNotDestroyed`, as in Rails.
- `AppContext::current()`: the app of the running request, job, task or test scope, for a model callback that queues a job or sends mail. `orm::Error::other(err)` returns that call's error from the callback. A `before_create`, `before_save` or `before_validation` callback may set a required column.
- `app.scope(..)`, `db.scope(..)` and `tx.scope(..)` take a model call without `async` around it: `app.scope(Post::count()).await`.
- `cargo loco destroy scaffold post` undoes a `generate`, `generate override` and the shared lists and mailer layouts included once nothing else uses them, and stops when a file was edited since, unless `--force` is given.
- Rails' spellings: `cargo loco s`, `g` and `d`, `generate migration AddSlugToPosts slug:string:uniq`, and Rails' names for field types.
- `transaction(async |tx| { .. })` in the prelude runs on the database in scope, and `tx.transaction(..)` inside it is a savepoint. A statement that names no database fails with `orm::Error::Scope` when none is in scope, and while a `begin()` guard of the same scope and database is open, because it would run outside the transaction: write `.on(&tx)`, or `.on(&db)` to run it outside on purpose. A scope error that nobody looks at is logged and sent to `ctx.errors`; `on_unseen_scope_error` changes what happens to it.
- `after_commit` callbacks run also when the caller goes away after `COMMIT` was sent, and `after_rollback` callbacks also after a panic, a client disconnect, a timeout or a dropped transaction. When the connection is lost during `COMMIT` neither runs, as in Rails. An error with no caller left goes to `ctx.errors`; `Db::on_callback_error` changes that, and `Db::finish_callbacks` waits for the callbacks still running.
- Form helpers for the views, and a `to_json` filter.
- `#[has_secure_password]` on a `#[model]`: a digest column, a virtual `password`, `authenticate`, `authenticate_by`, `password_salt()` and reset tokens. Digests are bcrypt, or argon2id with `algorithm = argon2id`; `password::set_cost` and `password::set_min_cost` set the cost, and an app booted in the test environment hashes with the lowest. A password is hashed off the async workers and before the write takes a connection; `hash_passwords()` hashes before a transaction of your own. When too many callers wait, the write fails with `orm::Error::PasswordQueueFull` (`503` in a response).
- `Session::purge_older_than(days)` in the generated `Session` model.
- Validation errors as objects, like Rails' `ActiveModel::Error`: `push`, `objects`, `matching(&ErrorFilter)`, `added`, `group_by_attribute`, `to_json_full`, and `ErrorKind::Named` for a type of your own. A message missing from the catalog is an error on request: `Error::MissingTranslation`. After a refused create, `ValidationErrors::record::<Post>()` is the record that was refused (Rails `invalid.record`), to correct and create again.
- A debug build warns in the log, with the place, when a write is built and dropped without `.await` (`let _ = post.destroy();`).
- More of Rails' validation on models: `confirmation`, `with = MyValidator`, `inclusion` in a text or an open range, `format(without = ..)`, `when` and `unless` with lists and closures, and contexts of your own with `#[model(contexts = [..])]`, `on` and `except_on`. `strict = MyError` on a rule returns your own error, `numericality` works on text columns, `uniqueness(within = Base)` looks among the rows of the base model of a shared table, and `validate::Context::None` checks a record without the rules of `create` and `update`.
- `loco_rs::orm::attributes`: attribute sets with types given at run time, like `ActiveModel::Attributes`. `loco_rs::orm::model_callbacks`: callbacks on a type that is no model.
- On a record: `slice`, `values_at`, `to_key`, `to_partial_path`, `serializable_hash`, `as_json` and `from_json`; on a model `model_name()`, with `#[model(model_name = "Blog::Post")]` to change it.
- PostgreSQL behind PgBouncer works in transaction mode. Loco refuses to connect through a pooler that would mix up the statements of its clients; the settings are under Breaking.
- Without prepared statements (`Db::unprepared_statement`, or `prepared_statements(false)` on the connection) a value is written into the SQL quoted, and only where a bind stands: a `?` or `$1` in a comment, a dollar quote or an `E'..'` string stays as it is.
- `server.max_connections`, off by default, and in development a warning when a request blocks a server thread for more than 250 ms.
- `#[derive(FilteredDebug)]`: `Debug` that hides the fields `logger.filter_parameters` names.
- `queue.process` settings for worker heartbeats and recovery, `Transaction::scope`, `Savepoint::scope` and `Db::pinned_protected`.
- `cargo loco db migrations import [--dry-run]` carries the migration records of a Loco 1.x database over from SeaORM's `seaql_migrations` to `schema_migrations`, in one transaction and without touching any other table. A record that matches no migration of the app stops it. Until it has run, `db migrate`, `prepare`, `reset`, `truncate` and the other schema commands refuse such a database before changing anything and name the command, and the app does not start on it, also with `auto_migrate: false`. The upgrade guide has a new [Upgrade from 1.x to 2.0](https://loco.rs/docs/extras/upgrades#upgrade-from-1x-to-20) section with every step, before and after, a migration for the dates and UUIDs 1.x wrote to SQLite, and what to do about each published extension.
- Inertia, as a starter: `loco new --assets inertia` (or "Saas App with Inertia" in the wizard) writes an app whose controllers render React pages, with a worked page, form and request tests. In such an app `generate scaffold` and `generate authentication` write Inertia pages. The guide is [Build an Inertia app](https://loco.rs/docs/how-to/build-an-inertia-app).
- Inertia responses follow the protocol of the version 3 client: the page data is in `<script data-page="app">`, `errors` is always a prop and holds what `Invalid::flash_errors` or `Session::flash_errors` flashed, flash messages are the page's `flash`, and error bags, nested partial props and redirects to a `#fragment` work. `InertiaConfig::from_file` takes the shell and the asset version from the frontend build, `InertiaConfig::share` and `Inertia::share` add shared props, and `forgery_protection` in `token` mode accepts the client's `X-XSRF-TOKEN` header. `inertia_page(&res)` reads the page in a request test.
- A Rails-style log: `logger.format: rails` (what `loco new` writes for development) prints one block per request (route, filtered params, each statement with the line that ran it, jobs enqueued, timings); `format: json` writes the same as one object per line. At level `info` in production the line has the count and time of the statements, not their text or bound values, as in Rails; development, tests and level `debug` have them. `database.query_log_tags` comments statements with their controller and action. Events are tracing spans (`process_action.controller`, `sql.orm`, `perform.job`, `deliver.mailer`); `Hooks::log_layers` adds an exporter and `logger.spans` turns the spans on. In development a server error answers with the source line, the SQL and the request. `ctx.errors.report(&err, context!(..))` sends to the sinks in `errors.sinks`. `database.strict_loading_by_default` makes a lazy association read an error; it is off in a new app. The development server writes `log/development.jsonl`, read with `cargo loco logs --since 5m --level error --json`.
- Attachments, like Rails' Active Storage: `#[has_one_attached(avatar)]` and `#[has_many_attached(photos)]` on a `#[model(crate = loco_rs::orm)]` model, `user.avatar().attach(upload).await?` and `user.avatar().url(&ctx)?`. Files go to `ctx.storage`, metadata to `loco_blobs` and `loco_attachments` (`cargo loco generate attachments` writes the migration). `destroy` purges a record's attachments. `loco_rs::attachments::routes(routes)` draws the routes that serve files and `direct_upload_routes(routes)` the ones that take browser uploads in the shape `activestorage.js` speaks. `md-5` and `mime_guess` become direct dependencies of the database features.
- `cargo loco app update`, Rails' `app:update`: compares the app's framework-owned files (config, bin, CI, tooling; `--all` for every file) with what `loco new` of this version writes for the same choices, and asks `(y)es (n)o (d)iff (m)erge` for each. A file the app has is replaced only after its diff was shown: unlike Rails' `a`, answering `a` takes the later new files and still asks about changed ones. `--pretend` only reports, `--yes` takes every change, reports the replaced text and refuses while such a file has changes git does not have, `--json` prints one object. A file with unresolved conflict markers stops it, and a generated secret stays with the setting it belongs to. `--fix` applies code changes, so far the `src/workers/` to `src/jobs/` directory rename (turning each worker into a `Job` is yours). `--all` asks about every file and does not take `--yes`. `loco-rs` embeds `loco new`'s templates through its build script.
- `cargo loco generate authentication`, Rails 8's generator: `User` and `Session` models, their migration, `sessions` and `passwords` controllers, `PasswordsMailer`, request tests, and the wiring in `app.rs` and `config/`. An app with a view engine gets HTML forms and a cookie; any other a JSON API whose JWT names a row in `sessions`, so tokens can be revoked.
- A new app has `licenses/ruby-on-rails.txt`, the MIT notice of Ruby on Rails: the sign-in, the error pages and the agent skill reuse its texts. Keep the file with the app's source.
- Encryption: `#[encrypts]` and `#[encrypts(deterministic, downcase)]` on a `String` or `Option<String>` field, and `EncryptedBytes` for a binary column. The keys come from the `active_record_encryption` credentials or `LOCO_MASTER_KEY`. To rotate, give `primary_key` a list: the last key encrypts and every key decrypts, see [Rotate encryption keys](https://loco.rs/docs/how-to/rotate-encryption-keys); more than one `deterministic_key` is an error at boot. Encrypted columns are filtered from the logs, and boot logs an error when stored values of a model in `Hooks::models` cannot be decrypted with the configured keys. A scheme names the database's default of its column in `COLUMN_DEFAULT`, so that a row that holds it can be read.
- `routes.layer(RequireAuthentication)`, `RequireUser::that(|user: &User| user.admin)` (403 for the others), `routes.allow_unauthenticated(..)`, `Hooks::authentication()` and `auth.strategies: [session, jwt, api_key]`: `CurrentUser<User>` works with every strategy (`SessionUser::find_by_claims`, `find_by_api_key`). In an app with `generate authentication`, the scaffold, controller and oauth generators write routes for it (`--no-auth` and OAuth routes go in `allow_unauthenticated`).
- Rate limits, on a route in `src/routes.rs`: `routes.post("/session", sessions::create).rate_limit(10, Duration::from_secs(180))`, and `RateLimit` with `by`, `with` and `name`.
- `server.hosts` (Rails' `config.hosts`), checked against every `Host` and `X-Forwarded-Host` header of a request, `server.csp` with a per-request nonce (`CspNonce`, `csp_nonce()`, `csp_meta_tag()`), `_method` in HTML forms (`method_override` middleware, on by default), and `logger.filter_parameters`.
- Encrypted credentials, like Rails': `config/credentials/<env>.yml.enc` (AES-256-GCM, safe to commit) with the key in `LOCO_MASTER_KEY` or the git-ignored `config/credentials/<env>.key`. `cargo loco credentials edit --environment production` opens `$VISUAL`/`$EDITOR` on the decrypted YAML (`--from-file` replaces it without a terminal), `credentials show` prints it. The decrypted file an editor works on is removed when the command ends, also by a signal, and the next `credentials` command removes what a killed run left behind (Unix). Read a credential by dotted name in config with `<%= credential(name="smtp.password") %>` (next to `get_env`, no default: a missing one fails the load), or in code with `ctx.credential("smtp.password")` / `Config::credential`. `cargo loco config show [--json]` prints the merged config with secrets as `"[secret]"` (values from credentials, secret-named keys, `headers`, passwords in URIs); `doctor --config` and `{:?}` of a `Config` mask the same way. `loco new` git-ignores the key files and `generate deployment` keeps them out of the Docker context.
- `Hooks::middleware(&mut MiddlewareStack)`, like `config.middleware`: `stack.insert_after::<RequestId>(layer)`, `insert_before`, `swap`, `remove::<PoweredBy>()`, `push`, `unshift`, by type. The stack arrives holding the built-in layers (settings stay in YAML); an anchor that is not in it fails boot with every missing name in one error, before the database is touched. `cargo loco middleware` prints the layers the app serves, outermost first and numbered (it used to print them innermost first), then the disabled ones.
- Every `cargo loco` command takes `--json` and `--yes` (the `cli::output` contract). Under `--json` stdout is one object: `{"ok":true, ..}` or `{"ok":false,"error":{"code","message","hint"}}`; progress a command prints goes to stderr. Exit status: 0 ok, 1 error, 2 usage (JSON too), 3 needs confirmation (a command that would ask or open an editor without a terminal, such as `app update` and `credentials edit`, or a production write without `--write`), 4 not found. `cargo loco help --json` lists every command, argument, output schema and exit code; `cargo loco help <command>` is the text help. `doctor` exits 1 with `doctor_failed` when a check fails. Long-running commands (`start`, `watch`, `scheduler`) print theirs when they are stopped. On Unix what a task, a `runner` script or a program the command starts prints on stdout goes to stderr under `--json`; the lines of a `runner` script are `output` in its object. `<command> --help --json` answers in JSON.
- `cargo loco <command> | head` no longer panics. A `println!` in a task or a `runner` script whose reader has gone away ends the command with status 141.
- `routes`, `describe`, `version`, `skills`, `watch`, `generate`, `doctor --config` and `doctor --wiring` do not connect to the database, and `middleware` and `doctor` answer without it. A connection that fails is `database_unreachable`, with what to do as the hint. A queue that takes no connection is `queue_unreachable` and a Redis cache `cache_unreachable`: the queue's error names its address, without the password, and `doctor` reports it as a failure, not as a queue that is not configured.
- Commands that find nothing to act on end with status 4: a missing folder given to `db seed --from` or `db fixtures load --from`, `jobs cancel` and `jobs retry --id` that match no job, a `scheduler --name` or `--tag` that matches no job, a missing `scheduler --config` file, and an unknown template in `generate override`.
- `cargo loco routes` ends with status 1 and `route_errors` when the routes have errors that would stop the boot. `doctor` says to run `cargo loco db prepare` when the database or its tables are missing. It finds the `Cargo.lock` of a cargo workspace, and a missing one is a failed check instead of the end of the command.
- A failed `validator` rule without a `message` answers in Rails' words, `is too short (minimum is 3 characters)`, where it answered its code, `length`. The 1.x body of `validation_response: bad_request` is unchanged.
- In development, a request whose body cannot be parsed is answered with the reason in `debug`. The answer in production is unchanged.
- These errors now say what to do: a port in use, an unknown fixture column, a mailer or cache that is not configured, a route name used twice, the `console` feature turned off, a wrong credentials key, strict loading, and a blocked host.
- Migrations: `remove_columns` and `remove_columns_with`; `say`, `say_subitem`, `say_with_time` and `suppress_messages`, whose lines `cargo loco db` prints; `add_enum_value_with` with `before`, `after` and `if_not_exists`; `t.timestamps().default(time)` in a `change_table`, as in Rails. A migration file that `migrations!` does not list is a compile error; name it in a comment in the list to leave it out. A removal (`remove_index`, `remove_foreign_key`, ..) with an option that nothing it finds has fails. The error of a failed migration names it. On PostgreSQL `statement_timeout` does not cut a migration, `e.float()` in an array is `real[]` (`e.double()` for a `Vec<f64>` field), and type names are quoted: write a name as the database holds it (`citext`, not `CITEXT`). On SQLite a change that rebuilds the table keeps the rows of tables that refer to it, rowids, the `AUTOINCREMENT` counter, triggers and views.
- `create_app` checks the middleware stack before it touches the database, so `Hooks::middleware` runs twice at boot.
- `cargo loco console`, like Rails' console: a [Rhai](https://rhai.rs) prompt over the models listed in the new `Hooks::models`. `--sandbox` rolls everything back on exit; `--read-only`, the default in production, makes the database refuse writes; on PostgreSQL `pg_read_file` and `pg_ls_dir` are refused too. `app.get("/posts/1").status` sends a request in-process, `reload()` rebuilds the app, and history is kept in `tmp/console_history`. `cargo loco eval '<expression>' --json` evaluates once (read-only unless `--write`), and `cargo loco runner file.rs` compiles and runs a Rust file with `ctx` and `db` in scope. All three are behind the new `console` feature, which needs `sqlite` or `postgres`. Without `--write`, `console` and `eval` refuse requests other than `GET`, `HEAD` and `OPTIONS`, SQL functions that act outside the transaction, enqueues, and storage and cache writes, and say why. The transactions, sessions, cache writes and in-process jobs of a handler called with `app.` stay inside the sandbox, and `ctx.db.acquire()` is refused there. `loco_rs::orm::console::rhai` has the parts of Rhai that an extension is written with; add `rhai` to your `Cargo.toml` for the rest.
- Rails' other database commands: `db prepare`, `db drop`, `db schema load`, `db migrate --to <VERSION>` (`db:migrate VERSION=x`), `--up` and `--down` for one migration, `db forward`, `db redo`, `db version` and `db abort-if-pending-migrations`. `db prepare` creates the database, loads `Hooks::schema` into an empty one, runs the migrations the schema does not hold, and seeds a new one; it never drops anything, and a database that has tables but no row in `schema_migrations` stops it. `cargo loco db migrations repair` clears a migration that stopped half way, and drops the invalid index a failed concurrent index left on PostgreSQL.
- `cargo loco credentials fetch smtp.password` prints one credential.
- `db migrate`, `db rollback` and `db abort-if-pending-migrations` refuse a version that was applied under another name than the app gives it, as when two branches pick the same version: the second migration would never run. Give it a version of its own, or, for a migration that was only renamed, run `cargo loco db migrations repair --applied`.
- `cargo loco db rollback` and `db redo` say when there was nothing, or less than asked for, to roll back, and `db rollback` without a number is refused right after a migration failed: `db rollback 1` reverts the one before it. `db status` ends with status 1 and `migration_dirty` when a migration stopped half way. `db prepare` and `db migrate` print a warning that names each migration the database has and the code does not. The app, `cargo loco doctor` and `db schema load` warn of migrations that are not applied. `db create` says that it created the database, and one that is there already is no error. `db create` and `db prepare` also create the queue's PostgreSQL database when it is not the app's, and `db drop` drops it too, with the jobs in it. On SQLite, the `db` commands that need a database do not create an empty one.
- `eval` and the console print the first 100 rows of a value (10 records of a query) and then `N more rows, use --limit <N> (0 for all)`. With `--json`, `eval` has the number left out in `more`. `loco_rs::orm::console` has `json_rows` and `inspect_rows` for it, and scripts can call `first_rows(n)` on a query.
- `cargo loco describe [--json]` prints the app's models (columns, associations, scopes), routes, jobs and tasks. `cargo loco skills [--check]` writes the agent skill files `cli.md` and `app.md` from the command line parser and that description.
- Compiler diagnostics for the traits an app implements (`Hooks`, `Initializer`, `Job`, `Task`, `SessionUser`, `Validatable`, `Mailer`, `Notifier`, `ViewRenderer`, `TenantModel`, `WebhookSource`, `OAuthHandler`): a missing impl now says what to write, via `#[diagnostic::on_unimplemented]`.
- Delayed jobs, like Active Job's `set(wait:)`: `Job::set()` with `wait` and `wait_until`, backed by `Queue::enqueue_at` and `QueueProvider::enqueue_at` (Postgres, SQLite and Redis implement it; other providers get a provided default).
- `cargo loco doctor --wiring` reports jobs, tasks and controller files that exist but are not declared in `mod.rs` or registered in `src/app.rs`. It also reports unlisted models and migrations, and `doctor` compares each listed model with its table. On PostgreSQL it names the fields whose type the column does not take, such as a `String` on an `interval`, and the tables that the database user may not read or write, with the `GRANT` to run.
- `ctx.clock` (`loco_rs::clock::Clock`), Rails' `travel_to` for Loco: the app's source of the current time. Tests move it with `freeze`, `travel`, `travel_to` and `travel_back` (feature `testing`), and every request runs inside it, including routes an initializer adds in `after_routes`. JWT, sessions, sealed cookies, webhook and notification timestamps, and the InMem and Database caches follow it. `loco_rs::clock::now()` reads it where no ctx is in reach. Redis TTLs, background jobs (including `BackgroundAsync` and `tokio::spawn`), the scheduler and streamed SSE/Turbo bodies stay on wall time.
- Flash messages for HTML apps, like Rails' `flash`: `Session::flash`, `flash_errors` and `flash_input` carry a notice, field errors and the submitted form across one redirect in a separate encrypted cookie. Read them with the `Flash` extractor or the `flash()`, `old()` and `field_errors()` Tera functions, which are registered on the view engines only, not in mailer templates. `flash_input` leaves out secrets, recursively and by case-insensitive name part (`passw`, `secret`, `token`, `_key`, `crypt`, `salt`, `certificate`, `otp`, `ssn`, `cvv`, `cvc`), as Rails' filter parameters do. A new `flash` middleware (default stack, active when `auth.session` is configured) removes the cookie after the first non-redirect HTML page. HEAD and prefetch requests do not use up the flash, `Session::clear()` and renew drop an unshown one, and the cookie is limited to about 2 KB.
- Typed services and settings: the `Service<T>` extractor reads a value from `ctx.shared_store` (a `500` naming the type when it is unregistered), `Db` is the loco-orm database handle, and `Settings<T>` is your `settings:` block as `Arc<T>`. `AppContext::settings::<T>()` parses the block once and caches it, so `after_context` can validate it at boot. Starters ship `src/settings.rs` (`AppSettings { support_email }`), validate it at boot and read it in the home controller.
- `.env`, `.env.<env>` and `.env.<env>.local` feed `get_env`, like Rails' dotenv. The real environment wins, including `LOCO_ENV`, `RAILS_ENV`, `RACK_ENV` and `NODE_ENV`; the files are skipped in production unless `LOCO_DOTENV=1`, and are never written into the process environment. Config rendering reports every missing `get_env` variable in one `Error::MissingEnvVars`, and a malformed line is reported by path and entry number only. `cargo loco doctor` lists the files and warns when `.env` is not gitignored. Starters add `.env.example`, gitignore `.env` and `.env.*.local`, and require `SUPPORT_EMAIL` in `production.yaml`.
- Validation at the edge: `Valid<Json<T>>`, `Valid<Form<T>>` and `Valid<Query<T>>` run the params struct's `validator` rules before the handler. `ValidWith<E>` also runs database rules declared in `impl ValidateWith` through `Rules::{unique, unique_except, exists, add}`; for an optional field, call `unique` only when the value is present. A rejection (`Invalid`) is a response for APIs and `invalid.flash(session)` for HTML forms. `Valid<Query<T>>` works in any argument position; `Valid<Json<T>>` and `Valid<Form<T>>` must be last. `loco_rs::validation::not_blank` ("can't be blank" for empty or whitespace-only strings) is new, and `ModelValidationErrors` gained `messages()` and `is_empty()`.
  - `errors.validation_response` chooses the answer of every failed validation (`Valid`, `ValidWith`, `Error::Validation`, `ModelError::Validation`): `unprocessable_entity`, the default, or `bad_request`, the `400` of 1.x. `loco new` writes the key in all three environments.
  - `generate scaffold` puts the rules on the model: `presence` on a required `string!` or `text!` column, `uniqueness` on a `^` column. The handlers save the record. A failed rule becomes the answer above in a JSON handler; an HTML handler sends the browser back to the form, with the errors. Scaffolded React forms show the errors per field.
- Cache counters, locks and stale-while-revalidate: `ctx.cache` gains `increment` / `decrement` (and `*_with_expiry`, whose TTL is set only when the counter is created), `lock(key, ttl)` returning a `CacheLock` guard, `with_lock(key, ttl, || async { .. })`, and `get_or_refresh(key, Refresh::fresh(d).stale(d), || async { .. })`. They are atomic on InMem (one process), Redis (Lua scripts, `SET NX PX`) and Database (single upsert statements). Locks live under `loco:lock:{key}`, the refresh lock of `get_or_refresh` under `loco:refresh:{key}`. New `CacheError::Unsupported` and `CacheError::NotAnInteger`; `CacheDriver` gets default-bodied `increment`, `try_lock`, `extend_lock` and `unlock`, so third-party drivers compile unchanged.
- `HttpError` trait (`impl HttpError for MyError`, then `?`; 5xx text never reaches the client), `Error::Http`, `.or_404()` on `Option` and `Result<Option<_>, _>`, and the `ErrorInfo` response extension. `#[derive(HttpError)]` lives in the new `loco-macros` crate, re-exported by `loco_rs`. Browsers get negotiated HTML error pages from `assets/views/errors/<status>.html` when the file exists (new `error_pages` middleware, `errors.pages`, default on); JSON clients are unchanged, and HTML is chosen only when `text/html` ranks at least as high as `application/json` and `*/*` in `Accept`. A page that fails to render is logged and the JSON answer is sent. Server-side starters ship `errors/404.html` and `500.html`.
- Routes are drawn in `src/routes.rs`, like Rails' `config/routes.rb`: `Hooks::routes(routes: &mut RouteSet)` with `get`/`post`/.., `resources!` and `resource!`, `namespace`, `scope`, `member`, `collection`, `nest`, constraints, defaults, redirects, mounts and per-scope layers. Every mistake in them (a verb and path drawn twice, a name taken twice, an axum 0.7 `/:id` segment, a constraint on a parameter the path lacks, a `Path` or `Record` argument the path cannot fill) is one boot error with file and line. `cargo loco routes` prints Rails' table (Prefix, Verb, URI Pattern, Controller#Action) with `-c`, `-g`, `--expanded` and `--format json`; `cargo loco doctor` runs the check. New dependency: `matchit` (pinned to the version axum uses).
  - `/posts/` answers as `/posts`, as in Rails, and shares its rate limit.
  - `Record<T>` with an integer key reads `/posts/1-first-post` as post 1, as Rails does, so `to_param` links work. A key that is not UTF-8 answers `400` instead of `500`.
  - `cargo loco routes` and the boot warn about two routes that Rails would try in the other order. A last `{param}` that the handler does not read stops the boot (name it `{_param}` if that is meant); Rails allows it. The routes are checked before `auto_migrate` runs.
  - `.subdomain("admin")` on a route, a scope or a resource is Rails' `constraints subdomain: "admin"`. `loco_rs::controller::routing::subdomain(parts, tld_length)` is `request.subdomain`.
  - `\d`, `\w` and `\s` in a route constraint match ASCII only, as in Ruby.
- URLs are built from the handler, like Rails' route helpers: `path(posts::show, id)` in a handler, `ctx.path(..)` / `ctx.url_for(..)` anywhere, `ctx.routes.path_named("post", id)` by route name, and `{{ path(to='posts::show', id=post.id) }}` in Tera. A renamed handler is a compile error instead of a dead link. `ctx.routes` is filled in every process: server, workers, tasks, seeds, the scheduler and the playground. `path()` refuses `.` and `..` values.
- `assert_response(&res, Expected::Success)` in `loco_rs::testing::prelude`, Rails' `assert_response`: a kind of answer or a status, and a failure shows the body or the redirect's target.
- `Vars::confirm` asks before a task does what cannot be undone. `--yes` answers it; under `--json` or without a terminal the task fails with exit status 3 instead of waiting.
- `generate model` and `generate scaffold` write `tests/fixtures/<table>.yml` with two rows, as Rails does. HTML scaffolds have a partial for one record, `_post.html`, which the show page includes.
- Fixtures: a reference to an unknown label is an error that names the row, the key and the label, and an unknown column is an error too. A PostgreSQL array column takes a list. `Fixtures::names` and `name` name the sets by their files. For a model declared `strict_loading_by_default`, `app.fixture` gives the type `<Model as loco_rs::orm::Model>::OfFixture`, which is not strict.
- The message of `generate controller` lists the routes it drew and says where to change them.
- `generate migration AddAgeToUsers age:int!` says that the column is `NOT NULL` without a default, and what that asks of the rows, fixtures and tests that are there.
- `generate controller admin/posts` writes a controller in a namespace, and `generate task posts publish` the task `posts:publish`. `generate mailer` writes a test for each mail. `generate model` refuses `references{polymorphic}`, which names no models, and says to write `morph{Post,Article}`. A field named `created_at` or `updated_at` is refused next to the generated timestamps, and written with `--without-tz`; it was left out before.
- `cargo loco dbconsole` opens `psql` or `sqlite3` on the app's database (in production only with `--write`), and `cargo loco test` runs `cargo test`.
- `loco new blog` takes the name as an argument, next to `--name`.
- The config of a new app reads `RAILS_LOG_LEVEL` and `RAILS_MAX_THREADS` when `LOG_LEVEL` and `DB_MAX_CONNECTIONS` are not set. `start` and `doctor` name a variable of Rails, such as `SECRET_KEY_BASE`, that is set and not read, with the setting Loco has for it.
- `generate` stops before it writes a file when the result could not work: routes that `src/routes.rs` already draws, a mailer or a join table the app has, a model whose migration lacks its columns, a name a type or a method already has.
- `cargo loco logs --file <PATH>` filters any log of JSON lines, and `--file -` standard input: `docker logs app 2>&1 | cargo loco logs --file -`. Without a log to read in production, the error says so.
- New Inertia apps with a database have `AppInertia` in `src/inertia.rs`, one place for the props of every page that depend on the request, such as the signed-in user (Rails' `inertia_share`).
- New apps have a `clippy.toml` and deny `unused_must_use` and `clippy::let_underscore_must_use`.
- The PostgreSQL types of `loco_rs::orm::pg` have `Serialize` and `Deserialize`, so a model with an interval, a range or an `inet` can be seeded, dumped and used in JSON. An interval is an ISO 8601 duration (`"P1DT2H"`), where Rails' JSON has whole seconds.
- `#[db_enum(bool)]` stores an enum in a boolean column: Rails' `enum :status, { enabled: true, disabled: false }`.
- `MessagePackRecord::dump` and `load` keep the relations a query loaded, and `RailsYaml` writes and reads a `Tracked` record with its changes (`dump_tracked`) and a record that is not saved (`dump_unsaved`).
- `sti(.., base = Self)` for a subtype below an abstract class, which is its own `base_class`.
- `destroy_all()` on a `has_many through`: every join row the association reads is destroyed through its own delete, and the targets stay.
- `Built::owner` and `Validator::owner` give the record an association builds or creates a row for, as Rails' `inverse_of` does.
- Migrations: `default_sql(..)` on timestamps, and `s.remove_constraint(table, name)` for a constraint of any kind. `db.schema().reset_pk_sequence_named(table, key, sequence)` resets a sequence the key does not own.
- `is_null()` and `is_not_null()` on a polymorphic field, `raw::quoting::quoted_time` for an instant, and `Header::Float` and `Header::Null` for an encrypted message.
- Some of what Rails has comes under another name or works another way here:
  - `/_loco/jobs`, the page that lists the queued jobs, answers only in development, and with `404` in every other environment. It can't be mounted behind a sign-in; use `cargo loco jobs list` and `jobs show` in production.
  - In a test, `app.assert_enqueued_jobs(n)`, `app.assert_enqueued_with::<MyJob>(&args)` and `app.perform_enqueued_jobs()` are for jobs, `app.deliveries()` and `app.assert_emails(n)` for mail, and `app.run_task("posts:publish", &[..])` runs a task by its name.
  - `Rails.cache.fetch` with `expires_in` is `ctx.cache.get_or_insert_with_expiry(..)`.
  - `path_names` of a resource takes both names: `PathNames { new: "nuevo", edit: "editar" }`. `ctx.routes.recognize(&Method::GET, "/posts/1")` takes the method by reference.
  - `jobs show` has a backtrace for a job that panicked, with `RUST_BACKTRACE=1` or `logger.pretty_backtrace`, and for an error made with `.bt()`. For any other `Err` it has the message only.
  - The files under `assets/i18n` translate the texts of views. They don't change the messages of model errors and validations: those come from an `orm::messages::Messages` your code builds and passes.
  - The binary in the image of the generated `Dockerfile` is linked to glibc, not static, so the runtime image needs glibc.

### Deprecated

These work in 2.x and are removed in 3.0:

- The 1.x names of the cargo features, such as `db-sqlite`, `auth_session` and `cache_redis`. The [upgrade guide](https://loco.rs/docs/extras/upgrades) lists the new ones.
- `mailer.smtp.secure`. Write `tls: starttls` for `secure: true` and `tls: none` for `secure: false`. With neither, the mailer now uses `starttls`; it was an error.
- `{{ get_env(..) }}` in a config file. Write `<%= get_env(..) %>`.
- `request::<App, _, _>(|request, ctx| ..)` and `request_with_config` in tests. Write `boot_test::<App>()`, which has `app.request`, `app.ctx`, `app.scope(..)` and `.request_config(..)`.

### Fixed

- A `Graph` or a nested entry that creates a record of an STI subtype writes its type, and one of a scoped model the values of its default scope. It failed with `Error::Decode`, or wrote a row outside the scope.
- Nested attributes: a new entry with a true `_destroy` is not listed by `graph.targets(..)`, an entry that holds only `_destroy: "0"` is not empty for `reject_empty`, and `errors.of_child(..)` answers what the record of an entry failed on.
- Every failure of `cargo loco` has a `code` of its own and a `hint` with the next step. Arguments that cannot be used, such as an unknown column type, a name that is not one of Rust, a task's missing argument or a port over 65535, end with status 2 instead of 1.
- A SQLite database that cannot be created, opened or written is named, with the setting to correct. It was `unable to open database file` or `File exists (os error 17)`.
- `cargo loco logs` takes `--limit`, and prints the newest 100 entries under `--json` when you give none; `more` says how many it left out, as `jobs list` does now.
- Commands that ask no setting, such as `generate`, `routes`, `version` and `scheduler --list`, run when a variable of `config/<env>.yaml` is not set.
- The console log has colours on a terminal only, not in a file or a pipe, nor with `TERM=dumb`.
- `{:?}` of a section of the configuration (`ctx.config.database`, `queue`, `cache`, `mailer`, `auth`) hides its passwords and secrets, as `{:?}` of the whole does. So does that of a task's `Vars`, and of what OAuth sign-in keeps between its two requests.
- `cargo loco task user:create .. password:-` reads the password from standard input: an argument is in the shell's history, and any user of the machine can list it. Your own tasks read a secret the same way with `vars.secret_arg("password")`.
- `cargo loco generate controller` with a controller that exists is an error, as in Rails. It used to say the file was skipped and exit with 0.
- `cargo loco generate` formats the files it writes or changes, and no other file of the app. It ran `cargo fmt` on all of it.
- Generators find the places they add code to by parsing the file: a signature over several lines, a body on one line, a missing marker comment or a missing `Hooks` method does not break the app or stop the generator. Where a file has a place once for each `#[cfg(..)]` (`fn draw`, `impl Hooks` and its methods, `migrations!`, the struct of a model), the code goes into every one; where it is not clear which is meant, the generator names the lines. `cargo loco doctor --wiring` warns about more than one `fn draw`, as a build has only one of them. A generator that fails writes nothing.
- Generators refuse a name that would not compile or migrate, and say which would: Rust keywords, a leading digit, a field given twice, a type the generated code already uses, an array column on SQLite, a reference to a table the app does not have. `generate model user` in an app that has a `User` is refused too; it wrote a second `create_users` migration.
- `cargo loco generate migration AddUserRefToThings` warns when no migration or model of the app has the table `things`.
- A migration whose name says nothing about its change is written empty, as in Rails. It panicked in `db migrate` until it was edited.
- Generators keep digits with their word, as Rails does: `item00:references` pointed at `item_0_0s` while the table was `item00s`. Migration names read tables of several words: `CreateUserProfiles`, `AddAgeToUserProfiles`.
- `generate scaffold` works in an app without `ts-rs` or `axum` in its `Cargo.toml`, and `generate mailer` turns on the `mailer` feature when the app has it off.
- A password reset link sets one password, also when two requests use it at the same moment: `User::reset_password`, as `loco new` writes it, answers `Ok(None)` when the password changed after the link was read.
- `cargo loco task user:delete` honours `--yes`, never asks under `--json`, and fails when it deletes nothing. It answered `"ok": true` with the user still there. An existing app has the old task in `src/tasks/user_delete.rs`: replace its question with `vars.confirm(..).await?`.
- The React pages of a scaffold with a nullable column pass `npm run build`. `New` and `Edit` share a new `Form.tsx`.
- Generated request tests check every key of the JSON, and every generated test reaches the database through `app.scope(..)`.
- The request test of a scaffold with more than 40 columns compiles. Its body was one `json!`, which reached the compiler's recursion limit.
- A client that sends a body over the limit, or to a request that is refused, can read the answer. The connection was reset while it was still sending. The rest of the body is now read and thrown away for up to 30 seconds.
- A multipart form over the body limit answers `413`, not `400`: `Error::Multipart` takes the error of `next_field()` and `bytes()` with `?`, and `Upload::from_field` returns it.
- The local storage driver refuses a drive prefix (`C:x.txt`) on every platform, not only on Windows.
- `doctor --config` masks a password that holds a `/`, one in a connection string or in SQL, and `notifications.webhook.url`.
- A response body that breaks off, such as a streamed export whose query fails, is logged as an error (`response failed`) in the request's span. Nothing told of it once the status was sent.
- `auth.session.store: redis` without the `redis` feature stops the start, not the first sign-in.
- Every combination `loco new` offers compiles and passes its tests. An app without a database whose queue is in PostgreSQL or SQLite did not. `Hooks::migrations` has a default for it, an empty list.
- `embedded-assets` finds the app's `assets/` when the target directory is somewhere else: new apps set `LOCO_APP_DIR` in `.cargo/config.toml`.
- `embedded-assets` takes every text file under `assets/views/` for a template and everything else for a static file. It went by the extension, so an `.html` file under `assets/static/`, `404.html` among them, was not served.
- `/` answers in a new app without pages, with the JSON `/api` had.
- The image from `generate deployment docker` starts the app: its `Dockerfile` had no command, so the container only printed the help. Both of its stages are Debian 13: the binary was built with a newer glibc than the image it ran in had, and did not start. It links with packed relocations, for less memory.
- A new app ignores every `.env` file, in Git and in its image: `.env.production` was committed, and one in a subdirectory was copied into the image. `generate deployment docker` writes the same patterns.
- The CI workflow of a new app builds the frontend after the tests, which write the TypeScript types it imports, with a fixed Node version. It starts PostgreSQL for a queue that needs it.
- `jobs list` and `jobs show` filter arguments and the last error; database errors and panics hide the values of filtered parameters and columns. `jobs dump` writes a file only its owner can read, because it holds the arguments in clear.
- `logger.pretty_backtrace` no longer sets `RUST_BACKTRACE`, so child processes do not see it.
- Delayed jobs never start early.
- On Redis, `queue.reaper` and `cargo loco jobs requeue` count the age of a job from when a worker took it, and with a reaper from its last heartbeat. It counted from when the job was queued, so a job that had waited was taken from a live worker and ran twice.
- A job that runs in the app's own process (`BackgroundAsync`) no longer overflows the 2 MB stack of its thread in a debug build.
- A test with a database of its own runs in it when the URL starts with `postgresql://` too; in 1.x it ran in the shared one. A passing test no longer panics when its PostgreSQL database cannot be dropped at once, and the next run removes the databases that are left, those of killed runs included.
- A response that cannot be serialized is answered like any other error, and the log names its type.
- An empty webhook URL or OAuth client means "not configured" and no longer breaks the whole configuration.
- PostgreSQL job queue: enqueueing works again as soon as the database is back, and does not wait for logins when the app starts under load.
- PostgreSQL and SQLite job queues: a worker finds the next job through the queue's index whatever the size of the backlog, and finishes a job and takes the next in one statement. An idle SQLite worker no longer reads through the jobs scheduled for later. A Redis worker sends the result of a job together with the claim of the next.
- Local storage streams a file in chunks of up to 64 KiB, not 4 KiB.
- A job queued in the process that runs the workers starts at once instead of at the next poll (`queue.poll_interval_sec`), or right after the commit when it was queued in a transaction. On PostgreSQL, workers in other processes are told of it with `NOTIFY` and do not wait for the next poll either. This takes one more connection for each worker process; `queue.enable_listen_notify: false` turns it off. On SQLite and Redis they still find it by polling.
- PostgreSQL job queue: queueing a job takes one round trip, and queues it once even when the connection was lost. While every connection of the queue is in use, one that has just queued a job goes straight to the next caller that waits to queue one.
- SQLite job queue: jobs queued at the same time are written together, one statement after another, in place of each waiting for the lock of the database file.
- Redis job queue: producers keep their connection, and a worker claims, finishes and queues a job in one round trip each. Workers of a process look through the queue together, at most once a second: a job of a higher priority still goes first at once, jobs of the same priority queued within that second may start in another order.
- A background job that blocks its thread from the start no longer holds up timers, sockets and tasks of the rest of the process. Even with another thread free, a Redis call next to such a job could hang for as long as the job ran. Blocking work still belongs in `tokio::task::spawn_blocking`: the job keeps one thread to itself.
- The in-memory cache moves an entry to the end of its LRU order in constant time.
- HTML views escape text in whole pieces. The output is the same.
- Generated apps read their translations in `assets/i18n` with `walkdir` instead of `ignore`, which started a thread per core and read the git ignore files for each language. A `.ftl` file that git ignores is now read too. For an existing app see [the upgrade guide](https://loco.rs/docs/extras/upgrades/#step-1-cargotoml).
- Files and streamed bodies are sent at once on a connection that is kept open. Each one could wait for the client to acknowledge the headers; the server now sets `TCP_NODELAY`, as Puma does.
- The Redis cache reads and writes in one round trip. It tested the connection with a `PING` before each call; now a call that finds its connection closed runs again on a new one. Counters and locks, which must not run twice, still test first.
- A scheduled job that outlasts `shutdown_timeout` is stopped, with `SIGTERM` and two seconds later `SIGKILL`, and logged. The scheduler, and `start --all`, used to exit and leave it running. `start --all` and `start --scheduler` now also wait for running scheduled jobs before they exit.
- The scheduler logs every job's next run at its start, and warns when it was late and passed over runs. Runs missed while no scheduler was running are still not made up, as the [guide](https://loco.rs/docs/how-to/schedule-jobs) now says.
- `cargo loco scheduler --list --json` returns the jobs as `{"jobs":[..]}` rather than a table as text, and `scheduler --tag` leaves out jobs that have no tags.
- Mails sent with `deliver_later` or `mail_multi` are queued with the priority from the mailer's `opts()`, 100 unless set, as the guide says. They were queued with priority 0.
- Jobs queued in one batch, or in the same millisecond on SQLite, run in the order they were queued. They ran in random order.
- `cargo loco task cleanup days:30 --environment production` ran in development: what follows the parameters goes to the task. It is now an error that says where the option belongs. The same holds for `-e` before the name of an environment.
- The `422` answer of a request with `#[validate(nested)]` fields lists their failures too, as `address.street` and `lines[0].quantity`. They were left out.
- The server lets as many new connections wait as the system allows (`net.core.somaxconn`, 4096 on most Linux). It was 1024: of more clients that connected at the same moment some had to try again, after a second.
- A scope that requires sign-in inside one that allows visitors now requires it. The inner one was ignored.
- `db seed --dump --reset` is refused. It dumped and did not reset.
- An OAuth sign-in that ends in an error of `on_sign_in` clears its state cookie, like every other one.
- `ctx.cache.increment` on Redis returned a rounded number above 2^53. The stored value was right.
- `cargo loco doctor` no longer creates the SQLite file it looks for: a missing one is a failed check.
- A notification that Slack or a webhook refuses with a `4xx` is a failure: `deliver_now` returns it with the status, `Report::failed` counts it, and the queued job fails without a retry. It counted as accepted. A channel that cannot be rendered no longer stops the others.
- `cargo loco scheduler --list` refuses a schedule that would stop the scheduler and names its job, and `cargo loco doctor` checks it.

### Changed

- With `logger.format: json`, all that `start`, the scheduler and the `db` commands that change a database print to standard output is JSON, one object per line: the line of each migration too, and `listening on ..` in place of the banner. `db status`, `db version`, `db schema dump` and `db migrations` still answer in plain text.
- A migration the database's user has no right to run says who that user is, in which database, and the statement that grants the right.
- The `Dockerfile` of `loco new` and of `generate deployment docker` sets `GLIBC_TUNABLES=glibc.malloc.tcache_count=100`: responses with many records are faster, for a little more memory. An existing `Dockerfile` needs the line added; see [the memory allocator](https://loco.rs/docs/how-to/deploy#the-memory-allocator)
- The `Dockerfile` of `loco new` and of `generate deployment docker` builds for size, with the whole program optimised at once: the binary is smaller and uses less memory, and the build takes longer. New apps have a `deploy` profile for it; `cargo build --release` is as before. An existing `Dockerfile` stays as it is; see [an image built for size](https://loco.rs/docs/how-to/deploy#an-image-built-for-size).
- A release build reads and parses the templates of a mail once, like the views, instead of for every mail: restart it after you edit one. A debug build still reads them for every mail. `mail_template` parses an embedded directory once in every build.
- An in-memory cache with a `max_capacity` of 16,384 or more, which the default is, has 16 locks instead of one. Each guards the entries of a sixteenth of the keys and evicts within its share, so what is evicted from a full cache is the least recently used of that share.
- A request's log line longer than 8 KB no longer stays in memory for each thread that wrote one.
- A request that queues more than 200 jobs names the first 200 in its log line and counts the rest: `jobs_left_out` in JSON, `.. 800 more jobs` in the Rails format.
- A job waiting in `BackgroundAsync` mode and a `loco_rs::spawn` task take less memory.
- SQLite: a statement waits for the write lock one `lock_timeout` in all, its turn among the app's own writers included. Writers that wait no longer keep reads out when they have every connection of the pool.
- SQLite no longer counts the memory it uses, so queries on several threads do not wait for the count's lock. `PRAGMA soft_heap_limit`, `PRAGMA hard_heap_limit` and `sqlite3_memory_used()` have no effect; limit memory with `cache_size`.
- `start` lets go of the context it sets up the logger with before the server makes its own. It used to keep both, so a server held a second connection pool, with an open connection per database, for as long as it ran.
- `loco-rs` is two crates: the framework is `loco-core`, which `loco-rs` re-exports whole, and `loco-rs` adds `loco_rs::testing`. `cargo test` after `cargo build` no longer compiles the framework a second time. Depend on `loco-rs` as before; every path, feature and log target keeps its name. An app that sets `[profile.dev.package.loco-rs]` needs the same lines for `loco-core`, as `loco new` writes them.
- `loco new` sets `lto = "off"` in `[profile.dev]`: Cargo ran ThinLTO inside every dependency that profile optimises. The optimisation levels stay. Add the line to an existing app that optimises dependencies in development.
- `loco new` writes a new development profile: dependencies build without debug assertions and overflow checks, except Loco's own crates; `loco-orm` is unoptimised, and the HTTP stack, serialization and tracing are lightly optimised. Copy the `[profile.dev]` sections into an existing app together: with debug assertions off for all dependencies, `loco-gen`, `loco-core` and `loco-rs` need them on.
- `loco new` builds the dependencies of a release as one unit each (`codegen-units = 1`). This makes the binary smaller, and a clean release build longer.
- `loco-gen` compiles to nothing without debug assertions. The generators were already development only, and a release build no longer spends time on their code.
- `loco new` writes `app::main()` in `src/app.rs`, and `src/bin/main.rs` only calls it: the command line is compiled with the app's library, so a rebuild links the binary instead of compiling it again. An existing app can do the same; `cli::main::<App>().await` in the binary keeps working.
- `cargo loco config show` and `doctor --config` print `[secret]` for every value under `settings:` that came from an environment variable or a credential. Any other text that came from a variable is masked too, unless it is a setting known to be plain, such as `host`, `level` or `bucket`. Errors about the config no longer quote a value from either. Words that look generated are masked inside a longer text too, such as the path of a webhook URL.
- A value from `get_env` or `credential` fills a string setting whatever it looks like, so a mailer password of only digits works.
- `cargo loco doctor --environment production` fails, and names the setting, for unsafe secrets and hosts.
- `loco new` and `generate oauth` write a random session secret for development and test, not the same one in every app.
- **`loco new` apps sign in with `generate authentication`.** The `/api/auth/*` starter is gone: no registration, email verification, magic links, `api_key` or `pid` columns, and `users.rs` is now `user.rs`. Existing apps keep their own code.
- `loco new` generates the download job, `src/jobs/` and `tests/jobs` only when a background option is chosen, and the starters write a real `cache:` block (InMem in development and test; Database or InMem in production). The `Null` cache now names the fix in its errors and warns once on a write.
- A failed request says why in its own log line, as in Rails, and in no other event: a `4xx` at `info` with `error`, a `5xx` at `error` with `error`, `error_details`, `error_causes`, `error_source` and `error_sql`, the statement that failed without its bound values. The events `controller_error`, `server_panic` and tower-http's `response failed` are written only where the log has no such line (`compact`, `pretty`, or a level above it). The details, causes and source of a `4xx` are in the line in development, in tests and where statements are logged; elsewhere they are not even built, since they may show what the client sent.
- While the server runs, a thread writes the log, and another one `log/development.jsonl`: request lines that arrive within ten milliseconds are written with one system call. A line on a quiet server is written at once, warnings and errors are written before the call that logs them returns, a full queue (256 KiB) makes the caller wait, and nothing is lost when the server stops or panics. A process killed with `SIGKILL` can lose the lines of its last ten milliseconds.
- Durations in the request log are rounded to the microsecond.
- The `static` middleware no longer sends `cache_control` with an error response or with the `fallback` file, so a missing file is not cached.
- `resources` and the `pluralize` view helper take singulars and plurals from the rules that also name the tables, which are Rails' own. `people` gives the route names `person`, `new_person` and `edit_person`, `moves` gives `move`. Words Rails has no rule for stay as they are: name the resource with `.name(..)`, or pass `plural`. An app no longer keeps compiled patterns for them.
- A new PostgreSQL app builds `sha2` optimized in development, as it does the other hashes. Every new connection hashes the password thousands of times, and a request test opens several connections. For an existing app, see step 12 of the upgrade guide.
- The `Debug` output of `auth::jwt::JWT` no longer shows the secret.
- A JWT whose claims are malformed is refused for that, before its audience is checked. It was refused before too, but with the audience error when both were wrong.

### Known limits

- The framework is tested on Linux only, so far. macOS and Windows have not been tried with 2.0, apart from the tests of the `loco` installer, which CI runs on Windows.
- Routes: `path(..)` with a value of the wrong kind or count for its route, or a `Path<Struct>` with a field that is not a `{param}` of the route, is found when the link is built or the request arrives, not when the app starts.
- Attachment URLs do not expire, as in Rails. No `Content-Security-Policy` is sent until you configure one, and HSTS is also sent over plain HTTP.
- A page that spends its time in the database gains little over Rails: with many clients and the database on the same machine, an index of posts with their authors was only slightly faster than in Rails.
- On PostgreSQL, with more tasks than connections in the pool (32 tasks on four cores), the slowest 1% of reads took longer than with plain `sqlx`: in the repository's own benchmark about 1.8 times as long to find one row and about 1.4 times to list 100, as the median of 41 runs. Single runs vary a lot, and some were far above that.
- Memory: an idle app uses a little more than on 1.4; built with the `deploy` profile it uses less. A burst of sign-ins takes more for some seconds, which is what hashing a password safely costs.
- On SQLite a short read runs on the thread that asks for it, without giving way to other tasks. Tasks that do nothing but short reads in a loop, one on every worker thread, hold up timers and other tasks; call `tokio::task::yield_now().await` in such a loop.
- `let _post = post.publish();`, where `publish` is your own `async fn` and `.await` is missing, does nothing and no tool reports it. The compiler, clippy or the log reports the other forms of this mistake.
- Build times: the first build of an app, its first `cargo check` and a clean release build take much longer than on 1.4. Building again after an edit takes about as long as before or a little longer, and building the tests after that is faster. The stripped release binary is larger; with the `deploy` profile it is smaller than on 1.4.
- Run exactly one scheduler process: two would enqueue each scheduled job twice.
- Job arguments are stored readable in the queue, as in Rails. Pass an id, not a secret.
- Without `--write`, the production console and `eval` refuse writes to the app's database. Code of the app that writes elsewhere, or opens a connection of its own, is not stopped.
- Four kinds of value are stored changed, without an error: a decimal is rounded to its column's scale, as in Rails; PostgreSQL cuts trailing blanks beyond the length of a `varchar(n)`; a time loses what is below a microsecond; and on SQLite a JSON document that is only `1.0` reads back as `1`. In JSON on PostgreSQL a float of `1e16` or more is stored as a whole number, as from Rails.
- A `destroy` that is refused inside an open transaction (`dependent = restrict_with_error`, or a callback that aborts) puts every row back. Rails leaves the children deleted that an earlier `dependent` relation removed.
- Rolling back `remove_column_with` brings the column back, and not the indexes that held it, as in Rails.
- Removing a column on SQLite keeps an index over several columns on those that are left, and a unique one stays unique, as in Rails. PostgreSQL drops it.
- `average` returns an `f64`, so the average of very large integers or exact decimals is rounded. `avg_decimal` is exact.
- `db migrate` warns about an applied migration that is missing from the code, and goes on, as Rails does.
- Some things can be written in two or more ways, as in Rails:
  - Commands: `db migrate` and `db:migrate`; `db seed` and `db fixtures load`.
  - Pages: templates, Inertia pages or a separate frontend, as you choose in `loco new`.
  - Routes and links: routes in `draw` and in `after_routes`; `path(..)`, `ctx.path(..)` and `ctx.routes.path(..)`; `Path<i64>`, `Path<Id<Post>>` and `Record<Post>`.
  - Responses: `format::json` and `render().json`; a `match` on `RespondTo`, `respond_to` and `respond_with`; `not_found()`, `Error::NotFound` and `.or_404()`.
  - Settings and services: `ctx.settings` and `Settings<T>`; `ctx.shared_store.get` and `Service<T>`.
  - Models: `Post::new().set(..).create()` and `Post::create(NewPost { .. })`; `post.change().set(..).update()` and `post.update(PostChanges { .. })`; a finder of the model and the same call on `query()`; `transaction` and `db.transaction`; `NoteView::new(&note)` and a `From` of your own.
  - Tests: `app.ctx` and `app.app_context`; `app.scope(..)` and `app.ctx.db.scope(..)`.
- Not every Active Record feature that the Rails Guides describe has the same name and shape in Loco. Some differ where Rust does not force it, most often `author.related(Author::books)` for `author.books`, and a few are missing. The [list of differences](https://github.com/loco-rs/loco/blob/master/loco-orm/docs/guide/differences.md) has those of the ORM.
- Coding agents still call functions that do not exist. The compiler refuses them; `api-index.md` and `orm-index.md` in the app's skill files list the real names.
- The generators do not rename: after `destroy` and `generate` with another field name, look for the old name in the code you edited.
- Renaming a column and its field on the model does not rename it in your API: the parameters, the response and the TypeScript type keep the old name until you change them, and neither the compiler nor the generated tests point at them.
- The blog in `examples/golden_blog` and a generated app differ from a minimal Rails blog in four small ways: `published()` also sorts by id, the time comes from `clock::now()`, the JSON sign-in is at `/api/session`, and the users fixture holds a `password_digest`. The `User` of `golden_blog` also names its password algorithm (`#[has_secure_password(algorithm = argon2id)]`), and its posts controller is in `src/controllers/api/`, where a new scaffold writes to `src/controllers/`.
- A full run of the repository's checks reports about 100 tests as ignored, a few of them twice. Each has its reason beside it. Most are examples in the API docs that need a whole app around them; the rest need something the normal run doesn't have, are slow, or build whole apps and run in a stage of their own.
- A generated migration that adds a required column fails on a table with rows, and tests that insert into the table need the new field. The generator says so.

## 1.4.0 - 2026-11-30

### Security

- The local storage driver refuses keys that would leave its root: `..`, `.`, a drive prefix, a backslash or a NUL byte. Since 1.3.0 a key such as `uploads/../../config/production.yaml` reached files outside `storage.path`. Upgrade if your app passes a name from a request to `ctx.storage`. The storage guide's upload example now strips directories from the client's file name. Reported by @orshih6.

### Added

- `format::respond_to` and `format::respond_with`: one action answers HTML or JSON, like Rails' `respond_to`. The opt-in `respond_to` middleware serves any route as JSON under a prefix such as `/api/v1`, or at `<path>.json` with `extension: true` (off by default), turning redirects into `{"ok":true,"redirect":to}`, sign-in redirects into `401`, and HTML-only answers into `406`.
- **Upgrading:** `middleware::Config` has a new `respond_to` field. Code that builds it as a struct literal without `..Default::default()` must add `respond_to: None`.
- `forgery_protection` middleware, Rails' `protect_from_forgery`. It refuses cross-site `POST`/`PUT`/`PATCH`/`DELETE` with `403`, using `Sec-Fetch-Site` and falling back to `Origin` against `Host`, and takes `exempt` path prefixes and `trusted_origins`. `mode: token` (with `auth_session`) checks Rails-style authenticity tokens from the `authenticity_token` field or `X-CSRF-Token` header, with the `csrf_field()`, `csrf_meta_tags()` and `csrf_token()` Tera functions and a `CsrfToken` extractor. Off by default; on in the server-rendered starter.
- `spa` middleware: serves a frontend build (e.g. `frontend/dist`) under a mount path, next to `static`. Client-side routes get `index.html`, missing files get a real `404`, hashed files under `assets/` are sent with `Cache-Control: public, max-age=31536000, immutable`, HTML and other files with `no-cache`. New clientside apps use it instead of `static`.
- View helpers with Rails wording: `time_ago_in_words`, `distance_of_time_in_words`, `pluralize`, `to_sentence`, `ordinalize`, `number_with_delimiter` and `number_to_human`. Each is a Tera filter and a Rust function in `loco_rs::controller::views::helpers`. The time helpers take RFC 3339 strings, dates or Unix seconds, and `now=` for tests. `pluralize` replaces Tera's built-in filter but keeps its behaviour when no `word=` is given. `number_with_delimiter` gained `delimiter=` and `separator=`. (#1913)
- Notifications: `Channel::slack_for(key)` and `Channel::webhook_for(key)` queue only a key. The URL, signing secret and headers are looked up through the app's `Destinations` (registered with `notifications::set_destinations`) when the job runs, so per-record secrets never reach the queue table and a rotated secret applies to jobs already queued. Existing channels and queued jobs are unchanged. Jobs from `_for` channels use new job payload variants that older workers cannot read, so in a rolling deploy upgrade the workers before, or together with, the web nodes that start using `_for` channels. A `_for` key that is gone when the delivery runs inline (`deliver_now`, `ForegroundBlocking`, recording) is counted as `skipped` in the `Report`.
- `loco_rs::net::OutboundGuard`: refuse outbound requests to loopback, private, link-local and other non-public addresses, checked on the address actually connected to (resolver, redirects and IP-literal URLs). The equivalent of Ruby's `ssrf_filter`.
- `SignedWebhook<S>` extractor: verifies HMAC-SHA256 signatures on incoming webhooks (GitHub-style, Stripe-style timestamped, and Loco's own notification webhooks) against secrets under `webhooks:` in config, with constant-time comparison and a replay window. A source with no entry or an empty secret answers `500` and logs an error naming the `webhooks.<name>.secret` key to set.
- Live page updates in the style of Turbo Streams (`loco_rs::controller::turbo`):
  - `TurboStream` / `TurboStreams` responses (`append`, `prepend`, `replace`, `update`, `remove` and more), which can render a Tera partial.
  - A `TurboStreamRequest` extractor that detects Turbo requests from the `Accept` header.
  - An in-process `Broadcaster`, kept in the shared store, that pushes streams to `<turbo-stream-source>` over server-sent events.
  - Broadcasts do not reach other processes yet. See the new "Live page updates" how-to.

### Changed

- **Slack and webhook notifications refuse non-public addresses by default.** A delivery to `localhost`, `10.0.0.0/8`, `169.254.169.254` and similar is logged as a warning, dropped without retrying, and counted as `failed` when it runs inline. Allow specific hosts, IPs or CIDRs with `notifications.outbound.allow`, or everything with `notifications.outbound.allow_private: true`.

  **Upgrading:** `cargo loco generate notifier` adds the allow list below only to config files that have no `notifications:` block yet, so an existing app does not get it. If you send to a receiver on your own machine in development, or to a test server with `stub: false` in tests, add it to `config/development.yaml` and `config/test.yaml` yourself:

  ```yaml
  notifications:
    outbound:
      allow: [localhost, 127.0.0.1, "::1"]
  ```
- **Slack and webhook notifications no longer use `HTTP_PROXY`, `HTTPS_PROXY` or `ALL_PROXY`**, even for public hosts: a proxy looks up the name out of the guard's reach. A deployment that reaches the internet only through a proxy will fail to deliver; a warning is logged when one of those variables is set. Open direct outbound access to Slack and your webhook hosts, or set `notifications.outbound.allow_private: true` to turn the guard off.
- `config::Notifications` has a new public field, `outbound`. Code that builds it with a struct literal must add `outbound: Default::default()` or end with `..Notifications::default()`.
- **Configurable signed-out handling.** `auth.session.navigational_formats`
  (Devise's setting, default `[html]`) picks which requests `CurrentUser`
  redirects to `sign_in_path` rather than answering `401` (`any` redirects
  every request), and `auth.session.return_to_param` names the parameter it
  adds. The return address is the full original path, under a nested router
  too, with its `/` left unencoded. For anything
  else, override `SessionUser::on_signed_out` (Devise's failure app);
  `session::signed_out` is the default.
- **`/auth/{provider}` origin.** `auth.oauth.origin_param` (OmniAuth's
  `origin_param`, default `return_to_param`) renames the post-sign-in path
  parameter. Without it, `SignIn::redirect_to` and `after_sign_in_path` come
  first, then a same-site `Referer`. Both accept relative paths only. Boot
  fails when the parameter is `remember` or not a plain name, or when
  `auth.oauth.state_cookie_name` is not a valid cookie name.
- **`sign_in` test helper** in `loco_rs::testing::prelude` (Devise's
  `sign_in user`): signs a test server in as a user id on any session store.
- `auth.oauth.state_cookie_name` sets the state cookie prefix.

- **Breaking:** `OAuthHandler::on_failure` takes the callback request's
  `&Parts` as its second argument, so a failure page can read headers or the
  view engine. Add `_parts: &axum::http::request::Parts` to overrides.
- The OAuth state cookie is encrypted (it carries the PKCE verifier), so
  `auth_oauth` now enables `auth_session_encrypted`. A sign-in in flight
  during the upgrade fails once with `invalid_state`; retrying works.
- **Breaking for struct literals:** `SessionConfig`, `OAuthConfig`,
  `oauth::StartParams` and `oauth::state::FlowState` have new public fields
  (`return_to_param`, `navigational_formats`, `origin_param`,
  `state_cookie_name`, `other`, `referer`). Code that builds them with a
  struct literal must add them (`..Default::default()` works for the two
  config structs).
- Generated apps also get the skill under `.agents/skills/loco/`, alongside `.claude/skills/loco/`, for Zed, Cursor and other Agent Skills clients (#1857, @paoValle).

## 1.3.1 - 2026-11-05

### Fixed

- Apps with `embedded-assets` no longer recompile `loco-rs` on every build.
- **SQLite apps could fail to boot with `PoolTimedOut`.** 1.3.0 runs the
  PRAGMAs on every new connection, and some of them read the database file,
  so opening a connection waits on any other connection's lock for up to
  `busy_timeout`. That wait counted against `connect_timeout` (500ms in
  generated test configs), so a busy file failed boot instead of waiting.
  SQLite pools now allow `busy_timeout` on top of the acquire timeout. Seen
  as intermittent test failures, mostly on CI and Windows.

## 1.3.0 - 2026-11-04

Cuts what a generated app compiles. On a SQLite app with auth, workers and
mail, a clean `cargo build` does 31% less compiler work (rustc instructions,
1550 → 1072 billion), the first `cargo test` after it 34% less, the graph
drops from 460 to 333 crates and `target/` from 2.7 GB to 1.9 GB. The
no-database starter does 44% less on a clean build (1039 → 580) and goes
from 336 to 210 crates. Six dependencies are replaced by
small native code, each run side by side with the crate it replaces on a
generated corpus before the crate went.

**Upgrading:** nothing to do if you use `loco-rs`'s default features. If your
`Cargo.toml` sets `default-features = false`, add whichever of the new
features below your app uses: `db-postgres` if it talks to Postgres (database
or `queue.kind: Postgres`), `compression` if it enables the
`compression` middleware, and `generators` if you run `cargo loco generate`.
For example:

```toml
loco-rs = { version = "...", default-features = false, features = [
    "cli", "with-db", "db-postgres", "compression", "generators",
] }
```

Leaving one out fails loudly rather than silently: `queue.kind: Postgres`
becomes an unknown config variant, an enabled `compression` middleware is a
boot error naming the missing feature, and `generate` is an unrecognized
subcommand.

### Breaking

- **Scheduler `shell: false` jobs no longer go through a shell.** The binary
  is run directly, so there is no shell expansion, and `run` is split into
  arguments with POSIX quoting (backslashes in Windows paths must be
  quoted). A line with unbalanced quotes is an error at scheduler start.
- **`task::Vars` is `#[non_exhaustive]`.** It gained a private field for the
  raw arguments, so build it with `Vars::from_cli_args`, `Vars::from_args` or
  `Vars::default()` rather than a struct literal. `Task::run` is unchanged.
- **Compression builds gzip only by default.** The `compression` middleware
  used to speak brotli, deflate, gzip and zstd. Enable `compression-full` to
  keep all four.
- **sea-orm-migration without its CLI.** Loco, the app template and the
  examples depend on it with `default-features = false`. An app that calls
  `sea_orm_migration::cli` itself must enable its `cli` feature.
- **Cron.** Loco parses cron itself. Runs land on the whole second, a `*`
  inside a list (`*,5`) parses, and a bare `L` in day of week or a day field
  of only commas is an error (croner accepted both, then never ran them).
- **JWT types are Loco's own.** `JWTAlgorithm` no longer converts from
  `jsonwebtoken::Algorithm`, errors are `auth::jwt::JWTError`, and
  `ModelError::Jwt` wraps it. Tokens are byte-identical to the ones
  jsonwebtoken issued; only HS256/384/512 were ever supported.
- **`hash_password` and `verify_password` need `auth`.**
  `hash::random_string` does not.
- **`cargo_config` needs `with-db`.** It only served `cargo loco db
  entities`.
- **Storage.** The local and in-memory drivers run on `tokio::fs` and a map;
  OpenDAL comes in only with `storage_opendal`, which `storage_aws_s3`,
  `storage_azure` and `storage_gcp` turn on. `drivers::opendal_adapter` and
  `Store` exist only with it. `StorageError` gains an `Io` variant.
- **New default-on `mailer` feature.** It carries the mailer and lettre.
  With `default-features = false`, list it if you send mail. Configuring a
  mailer without it fails at boot with a message naming the feature.
- **In-memory cache.** `Inmem::new(max_capacity)` replaces
  `Inmem::from(moka::Cache)`; `InMemExpiry` and `Expiration` are gone.
  `max_capacity` counts entries, as it always did; the docs said bytes.

- **`cargo loco jobs purge` spares unfinished jobs.** Without `--status` it
  used to delete old `queued` jobs too. It now deletes only completed, failed
  and cancelled ones; pass `--status queued` (or `processing`) to purge those.
- **Queue ids are unique.** `pg_loco_queue` and `sqlt_loco_queue` get a
  primary key on `id` (a unique index on an existing SQLite table). Setup
  stops with a message naming the id if an existing table holds duplicates.

### Added

- **Notifications** (#1889), behind the `notifications` feature.
  - A `Notifier` trait with Slack, signed-webhook and email (with `mailer`)
    channels. `deliver_later` enqueues on the background queue and retries
    with exponential backoff; `deliver_now` sends inline. Webhooks are signed
    with HMAC-SHA256 over `"{timestamp}.{body}"`, and `verify_signature`
    checks them on the receiving side.
  - A permanent 4xx (other than 408 and 429) is logged and dropped rather
    than retried. Secrets and Slack URLs print `<redacted>` in `Debug`.
  - `cargo loco generate notifier <name>`, and `notifications.stub` to record
    deliveries in tests instead of sending them.
  - `Queue::register_with_retry_policy` registers a worker with its own
    retry policy (Postgres and SQLite queues).

- **SQLite in production, the Rails 8 way** (#1832).
  - The SQLite PRAGMAs now apply to every pooled connection, for the app
    database and for the SQLite queue's own pool. Before, they ran once on
    whichever connection the pool handed out, so `busy_timeout`,
    `synchronous` and `foreign_keys` were missing on the rest. The defaults
    are `journal_mode=WAL` (skipped for `:memory:`), `synchronous=NORMAL`,
    `busy_timeout=5000`, `foreign_keys=ON`, `journal_size_limit`, `mmap_size`
    and `cache_size`.
  - `database.sqlite.pragmas` and `queue.pragmas` override or add PRAGMAs.
    `database.run_on_start` still runs, after the defaults, but no longer
    replaces them.
  - **`cache.kind: Database`**, a cache in the app database (Postgres or
    SQLite) with TTLs and batched sweeping of expired rows, in a `loco_cache`
    table Loco creates itself. With the SQL queue it means a one-server app
    needs no Redis.
  - New how-to, "Run SQLite in production": the defaults, the single-writer
    caveat and backups with Litestream.

- **Task arguments are passed through raw.** `cargo loco task import *.csv
  --dry-run` no longer fails on tokens that are not `key:value`. Every token
  reaches the task through `Vars::args()` (feed it to `clap`, or use it as a
  file list); `key:value` tokens still fill `vars.cli` and `cli_arg`.
  (#1730, @pweaver)
- **`.or_err("message")` in the prelude.** Turns a `Result` with any
  `std::error::Error` into a `loco_rs::Result` with your message, keeping the
  original as `source()`, and does the same for `Option`; `.or_err_with(||
  ...)` builds the message lazily. Named so it never clashes with
  `anyhow::Context`. (#1751)
- **OAuth2 sign-in, signed cookies and `CurrentUser`** (#1884). Three
  opt-in features. `auth_session` gives `SignedCookies`, a cookie-backed
  `Session`, and `CurrentUser<U>` / `MaybeCurrentUser<U>` over
  `SessionUser`, keyed off `auth.session.secret`; production refuses the
  development default and `loco doctor` reports a missing or short secret.
  `auth_session_encrypted` adds `EncryptedCookies`. `auth_oauth` adds
  `/auth/{provider}`, its callback and `/auth/sign_out` for GitHub, Google
  and generic providers, with PKCE, a per-provider state cookie, a same-site
  `return_to` and an `OAuthHandler` trait (`on_sign_in`, `on_failure`).
  `cargo loco generate oauth <provider>` writes and mounts the controller
  and adds the provider to every environment's config.
- **Server-side sessions and remember me** (#1842). `auth.session.store` is
  `cookie` (default, nothing changes), `database` or `redis`. A server-side
  store keeps the data on the server and puts only a signed random id in the
  cookie, so `session.clear()` really ends a session and
  `auth::session_store::sign_out_everywhere` ends all of a user's. The
  `database` store keeps them in `loco_sessions` and `loco_remember_tokens`,
  which `db prepare` or the first use creates, and stores only a SHA-256 of
  the id (`with-db`; Postgres and SQLite); `redis` needs `cache_redis`. A server-side session lives
  `auth.session.ttl` (default one day, sliding) and its cookie has no
  `Max-Age`; `max_age` applies to the cookie store only. Writes to an
  existing session never recreate it, so a request in flight cannot undo a
  sign-out, and a new user id rotates the session id by itself.
  `Session::remember()?` and `auth.session.remember_for` add Devise-style
  remember me: a rotating token with theft detection that tolerates parallel
  requests and a lost response; the series keeps the lifetime it was
  created with, and a replayed token revokes every session and series the
  user has. The `redis` store needs a single node (no Cluster). `ttl: 0`,
  a `remember_for` over 400 days or not longer than `ttl`
  and equal cookie names are boot errors. Remember me with the `cookie` store is a boot
  error (and `remember()` returns an error; `?remember=1` is ignored).
  `Session`, `CurrentUser` and OAuth sign-in work unchanged on every store;
  `?remember=1` on `/auth/{provider}` and `SignIn::remember()` opt in. A
  server-side store needs the new `auth_session` middleware, which the
  default stack includes. `Session::from_parts` is now `async`.
- **Storage from config** (#1840, @robertazzopardi). A `storage:` block
  picks the default driver: `kind: Local` (with `path`), `Aws`, `Gcp` or
  `Azure`, behind their `storage_*` features. `Aws` takes an `endpoint` for
  MinIO or R2, works without keys, and treats empty key strings as unset so
  env-templated blanks fall back to environment or instance credentials.
  Secrets print `<redacted>` in `Debug`. With no block, storage stays
  `Null`, as before, and `Hooks::after_context` can still replace it.
- **`db-postgres`, `compression` and `generators` features**, on by
  default, plus `compression-full`, so apps built with
  `default-features = false` can leave out dependencies they never use. The
  mirror image of `db-sqlite` (#1828), and the "feature-flag heavy
  middleware" item from #937.
  - `db-postgres`: the Postgres SeaORM/sqlx drivers, the Postgres queue and
    Postgres test helpers. A SQLite-only app skips `sqlx-postgres`.
  - `compression`: the `compression` middleware, gzip only.
    `compression-full` adds brotli, deflate and zstd, and with them a C build
    of libzstd.
  - `generators`: `cargo loco generate`. `loco-gen` pulls a second (Tera 1)
    template engine through `rrgen` and was compiled into release builds,
    where `generate` does not exist.

  `loco new` lists `generators` and `compression` whenever it emits
  `default-features = false`, and `db-postgres` for a Postgres queue.
- **Unique jobs.** `Queue::enqueue_unique` and
  `BackgroundWorker::perform_later_unique`: a queued job with the same worker
  and key absorbs repeat enqueues. A partial unique index enforces it, so
  concurrent callers share one job, and a new one can queue while the
  previous one runs. SQL queues only; Redis returns an error.
- **Retries with backoff.** `BackgroundWorker::max_retries` and
  `retry_backoff` requeue a failed job with exponential backoff, capped at
  one hour. The defaults keep failing on the first error.
- **Heartbeats.** A running job refreshes `updated_at`, so the reaper only
  requeues jobs whose worker died.
- **Queue indexes (#1849).** The Postgres and SQLite queues create a partial
  index for the dequeue scan and a `(status, updated_at)` index for the
  reaper and retention, plus the primary key above. Dequeue and
  complete/fail no longer scan the whole table. On Postgres, setup runs in
  one transaction under an advisory lock, so apps starting together are
  safe; on an existing table it takes a brief write lock while the primary
  key and indexes build, longer the more rows the table holds (purge old
  jobs first on a very large one).
- **`queue.retention` (#1850).** Opt-in deletion of finished jobs on the
  Postgres and SQLite queues, next to `reaper`: `completed_days`,
  `cancelled_days`, `failed_days` (each optional; a status left out is kept)
  and `interval_seconds` (default 3600). Age counts from when the job
  finished (`updated_at`); rows go in batches of 1000, and queued and
  processing jobs are never touched. Off unless set.
- `initialize_database` adds the `attempts` and `unique_key` columns to an
  existing queue table on Postgres and SQLite.
- **`testing-core`**: the request, mailer and database test helpers without
  the HTML selector assertions (`testing-html`). `testing` is both.
  Generated apps use `testing-core`, which saves recompiling about 60 crates
  on the first `cargo test`.
- **`app::serve_router`**, the body of the default `Hooks::serve`, for an
  app that overrides `serve` and still wants the stock server.

### Build

- **Generated apps compile only their own database driver.** `loco new`
  lists loco-rs's default features without `db-postgres` for a SQLite app
  and without `db-sqlite` for a Postgres app, and the template emits only
  the matching sea-orm driver. Connecting to a `postgres://` URL without
  `db-postgres` fails at boot with a message naming the feature.
- Generated apps build dependencies without debug info, which halves
  `target/` while keeping debug info for app crates.
- Gone from generated apps: rstest, insta `redactions` and `yaml`, and
  sea-orm-cli.
- The generator templating that came from rrgen lives in loco-gen on Tera 2,
  so apps no longer build two Tera stacks.
- Gone from the graph: tokio-cron-scheduler, croner, and the chrono-tz and
  num-derive they brought.
- Gone from the graph: jsonwebtoken and the RSA, P-256/P-384 and ed25519
  code it compiled.
- argon2 compiles only with `auth`.
- Gone from the graph: cargo-lock and its second toml stack. `loco doctor`
  reads `Cargo.lock` line by line.
- OpenDAL compiles only with the storage features that use it.
- lettre compiles only with `mailer`.
- byte-unit is gone; `body_limit` and the `number_to_human_size` filter parse
  and format sizes in Loco.
- moka is gone from the graph.
- The default `Hooks::serve` and `logger::init` compile once in Loco rather
  than in every app crate; the app binary generates half the code it did.

### Fixed

- **Fallback page hint.** The default 404 page told you to look for a
  `fallback:` setting that generated configs do not contain; it now shows
  `server.middlewares.fallback.enable: false`. (#1852)
- **A `fallback.file` page answered 200.** The `fallback` middleware served
  its file through `ServeFile`, which reports 200 for a file it finds, so an
  unmatched route set to `assets/static/404.html` answered 200 and the
  `code` setting did nothing. It now answers with `code` (404 unless set).
  If you pointed `fallback.file` at an SPA's `index.html` and relied on the
  200, set `code: 200`, or use the `static` middleware's `fallback`, which
  is the documented way to serve an SPA.
- **A new Postgres app with a Postgres queue pointed the queue at a database
  that did not exist.** `queue.uri` in the generated development and test
  config defaulted to `loco_development` / `loco_test`; it now uses the app
  name, like `database.uri`.
- **Generated Postgres apps get 5 connections in development and test.** A
  one-connection pool stalled any code that held a transaction while another
  query or a job needed a connection. SQLite keeps 1.
- **The scheduler stops on SIGTERM.**
- **Overwriting an in-memory cache key kept its old expiry.** A plain
  `insert` over a key set with `insert_with_expiry` now keeps it for good.
- **S3, Azure and GCS requests failed** with "default HTTP transport is not
  installed". OpenDAL 0.58 moved its HTTP client behind features; the
  `storage_*` features now enable it. (@mccormickt)
- **`generate model` and `generate scaffold` without `sea-orm-cli`** applied
  the migration and then failed before writing the entity, so a rerun added
  a second migration for the same table. They check for the CLI first and
  write nothing if it is missing. (@tomersein)
- **Redis enqueue timed out after an idle spell.** The producer connection
  kept redis's 1s connect and 500ms response defaults, so a slow reconnect
  failed a request that had already committed. It now has explicit
  timeouts, like the worker's. (@mikosco4real)
- **Job dumps keep arbitrary-precision numbers.** (@wheregmis)

## 1.2.0 - 2026-09-22

Ships a Loco skill so coding agents write idiomatic Loco without guessing,
adds presigned storage URLs, row-level multi-tenancy, Tera components and
Postgres-only builds, and fixes a long list of defects in the app `loco new`
generates — including a server-side app that returned 404 at `/`.

**Upgrading:** nothing to do for most apps. Two behaviour changes are listed
below; neither needs an edit unless you were relying on the old behaviour.

### Breaking

- **`perform_later_with_priority` now returns an error when no queue provider
  is configured.** It previously logged and handed back a fabricated job id,
  so an app with a misconfigured queue was told every enqueue had succeeded.
  It now returns `Error::QueueProviderMissing`. (#1821, @mccormickt)

- **`ExprTrait` is no longer re-exported from the prelude.** It is
  `impl<T> ExprTrait for T where T: Into<Expr>`, and primitives are
  `Into<Expr>`, so it reached every value in every file that globs the
  prelude: `n.max(1)` stopped compiling, and `n.eq(&3)` kept compiling while
  returning an `Expr` instead of a `bool`. Import it explicitly if you need
  it.

### Added

- **Presigned storage URLs.** `ctx.storage.presign_get(path, ttl)` and
  `presign_put(path, ttl, PresignPutOptions)` hand a client a time-limited URL
  that talks to S3, Azure Blob or GCS directly, so large uploads and downloads
  skip the app. Drivers that cannot presign return an error; on
  `ReplicatedStrategy` presigning is primary-only. (#1827, @robertazzopardi)

- **Row-level multi-tenancy**, behind the opt-in `multi-tenancy` feature.
  `TenantEntity` names an entity's tenant column, `.in_tenant(id)` scopes
  selects and bulk updates/deletes, and `set_tenant` assigns the key on new
  records and refuses to overwrite a different one. Scoping is explicit at the
  call site; a query without `.in_tenant` is unscoped. (#1824, @shuvroroy)

- **`TeraView::render_component`** renders a single Tera 2 component by name,
  autoescaped like `render`. Plus a guide to converting Tera 1 templates to
  Tera 2 with an AI assistant, covering the places it gets subtly wrong.
  (#1822, @schungx)

- **Postgres-only builds.** SQLite support is now its own `db-sqlite` feature,
  on by default. Apps that set `default-features = false` and leave it out
  skip `libsqlite3-sys` and its C toolchain entirely. (#1828, @robertazzopardi)

- **A Loco skill for coding agents.** `skills/loco/` carries the framework's
  doctrine, a generated API index covering `loco-rs` and Sea-ORM, and ten
  task recipes. `loco new` writes it into every generated app under
  `.claude/skills/loco/`, matched to that app's crate version, and it is
  served at <https://loco.rs/skills/loco/>. `cargo xtask agent-skill --check`
  keeps the derived outputs from drifting out of step with the source.

- **Batch job enqueueing.** `perform_all_later(&ctx, args_list)` and
  `perform_all_later_with_priority` enqueue many jobs in a single round trip,
  atomically, on all three backends. Fanning out with a loop of
  `perform_later` cost N round trips and could leave the queue half-populated
  when one of them failed. (#1821, @mccormickt)

- **`cargo loco task user:delete`** in generated apps, beside `user:create`.
  Takes a pid, prints the user it matched, and confirms before deleting;
  `force:true` skips the prompt for scripted use. (#1708, @floscodes)

### Fixed

- **A Redis worker could stop draining its queue while the process stayed
  up.** `redis` 1.x changed its default connect timeout from none to one
  second and its response timeout to 500ms, so on a small instance booting
  against a managed Redis the worker failed to connect and exited; a dropped
  connection mid-run also ended it. Workers now use explicit timeouts, retry
  with backoff, and reconnect on a dead socket. (#1831, @mikosco4real)

- **A server-side app returned 404 at `/`.** `assets/views/home/hello.html`
  shipped with a test that rendered it and no route that served it, so the
  first URL anyone opened was a 404. Generated apps now ship
  `controllers/page.rs` and a request test that exercises the route rather
  than the template.

- **Nine defects in the generated SPA.** No sign-up page — the SaaS starter
  ships JWT auth as its headline feature and told users to
  `curl POST /api/auth/register`. A Vite dev proxy hardcoded to port 5150
  while the backend reads `PORT` from config, so overriding the port sent
  every `/api` call somewhere else. A dead-end `Home.tsx`. Booleans rendering
  as blank cells in both list and detail views. List and detail disagreeing
  on which column holds the title, producing links with no text. And
  `vite build` never typechecking, because esbuild strips types without
  checking them — it is now `tsc -b && vite build`.

- **Scaffolded controller actions were all routed as `GET`.** `create` was
  reachable by `GET`, `delete` by `GET`. Actions are now wired to the verb
  their name implies, and the generated tests call them that way.

- **TypeScript bindings were written for apps with no frontend.**
  `#[ts(export)]` is a side effect of `cargo test`, not an annotation, so
  running the suite in an `--assets none` app conjured a
  `frontend/src/bindings/` tree out of nothing.

- **The generated model test asserted nothing.** It booted the app, seeded,
  and returned. It now queries the entity, which fails when the migration and
  the entity disagree — a renamed column, a type that does not round-trip, a
  migration that never ran.

- **The generated Dockerfile pinned a Rust older than the crate's MSRV**, so
  `cargo loco generate deployment docker && docker build` failed on a freshly
  generated app.

- **The prelude withheld Sea-ORM query traits every app needs.** It carried
  `QueryFilter` but not `QueryOrder`, so `.filter()` compiled and
  `.order_by_desc()` on the next line did not — reported as a missing method
  rather than a missing trait. Loco had been working around this in its own
  generated scaffold.

- **The prelude's `Pager` re-export was not gated behind `with-db`**, so
  every DB-less app failed to compile `loco-rs` itself.

### Docs

- "The Tour" rewritten against what the generator actually emits today.
  (#1829, @Data5tream)
- Indonesian README. (#1823)
- A copy-paste agent prompt for upgrading 1.0 → 1.1.
- The Japanese README could not reach the English or Spanish translations.

### Internal

- CI pinned its toolchain instead of floating on `stable`, which meant new
  pedantic and nursery lints turned master red on a calendar rather than on a
  change. `style` also gated seven other jobs, so a lint error in an
  unrelated file reported build, test, msrv and examples as SKIPPED — two
  contributors spent two weeks looking at a red X that was ours. A weekly
  `lint:future` job now runs the same lints on `stable` and `beta` so the
  next set arrives as a scheduled failure instead of on someone's PR.

## 1.1.0 - 2026-08-15

Moves the template engine to Tera 2, makes configuration files valid YAML,
opens up the storage API, and adds an AWS Lambda deployment target.

**Upgrading:** for most apps this is a one-line change — bump
`fluent-templates` from `0.13` to `0.15` in `Cargo.toml`. That crate supplies
the `t()` i18n function in generated apps and pinned Tera 1; 0.15 moved to
Tera 2. Verified by generating an app and compiling it with no other edit.

Beyond that, only apps that register **their own** Tera filters or functions
need work (see the breaking note below), and only templates using
`{% macro %}`/`{% import %}`, `v.0` array access, or relying on undefined
variables rendering empty need editing — Tera 2 replaced macros with
components, requires `v[0]`, and errors on undefined variables.

That last one applies to **mailer** templates as well as views: they render
through the same Tera 2 instance, so a mail template referencing an optional
field that is sometimes absent now fails at send time where Tera 1 rendered
an empty string. Add `| default(value="")` to those references.

### Breaking

- **Scaffolded `list` endpoints changed their JSON contract**, and now use the
  framework's own pagination instead of a second, parallel one. The scaffold
  had its own `ListParams`, its own paginator arithmetic, and an envelope with
  no `total_pages` — while `query::PaginationQuery` + `query::paginate` already
  existed and carried it. The generated handler is now four lines over
  `query::paginate`, and `Page<T>` (`src/dtos/common.rs`) is built by
  `Page::from_query`.

  On the wire: `per_page` → `page_size`, `total` → `total_items`, and
  `total_pages` is added — the metadata field names are `PagerMeta`'s, so an
  app has one pagination vocabulary whichever envelope a handler returns. The
  query parameter is likewise `page_size`. Existing apps keep the code they
  already generated; regenerating, or updating by hand, is a rename plus one
  new field. The typed frontend's `bindings/Page.ts` regenerates from `ts-rs`.

- **`QueueProvider` gains a required `retry_failed` method.** Custom queue
  provider implementations must implement it; all three built-in drivers do.
  (`Queue::retry_failed` is the inherent forwarding method on the handle and
  requires nothing of anyone.)

- **Storage `StoreDriver` / `StorageStrategy` gain required `list` and `stat`
  methods** (and `StorageStrategy` also requires `exists`). Custom driver and
  strategy implementations must implement them. Built-in drivers/strategies
  already do. The `Storage` facade exposes matching `exists` / `list` / `stat`
  (and `*_with_policy`) APIs alongside the existing upload/download/delete
  surface. Under `ReplicatedStrategy` in mirror mode, `exists` and `list` treat
  a miss (`false` / `[]`) the way the other reads treat an error and fall back
  to secondaries; backup mode stays primary-only.
  ([#1805](https://github.com/loco-rs/loco/pull/1805))

- **The template engine is now Tera 2.** `tera::Tera` appears in Loco's public
  API (`PostProcessFn`, `HotReloadingTeraEngine::engine`, `TeraView::tera`,
  `Error::Tera`, `register_filters`), so custom filters and functions must move
  to Tera 2 signatures: filters now take `(Arg, Kwargs, &State)` over Tera's own
  `Value` rather than `(&Value, &HashMap)` over `serde_json::Value`.

  Loco absorbs the rest. Tera 2 dropped `get_env` — which every Loco config
  depends on — so Loco registers its own with Tera 1 semantics. View loading
  moved to `tera::load_from_glob`, which yields the same template names Tera 1
  produced, so existing `render("home/hello.html")` calls are unaffected.

- **Newly generated apps require their production secrets to be set.** The
  generated `config/production.yaml` takes no defaults for secrets or
  addresses, so a missing one stops the app at startup with the variable's
  name rather than falling back to a development value. Always required:
  `DATABASE_URL`, `JWT_SECRET`, `HOST`. Required too, when the app was
  generated with the corresponding component: `REDIS_URL` / `QUEUE_URL` for a
  Redis or database-backed queue, and `MAILER_HOST` / `MAILER_USER` /
  `MAILER_PASSWORD` for a mailer. Existing apps are unaffected — their config
  files are their own. See *Fixed* below.

- `doctor::Resource` is now `#[non_exhaustive]` and has gained a
  `ProductionSafety` variant. The variant is **first**, and `Resource` is the
  key type of the `BTreeMap` the doctor report is built from, so its derived
  `Ord` sets the report's display order — production safety now leads, and
  every other variant shifts by one. Code comparing or sorting `Resource`
  values sees the new order.

- **The three built-in number filters take Tera 2 signatures.**
  `views::tera_builtins::filters::number::{number_with_delimiter,
  number_to_human_size, number_to_percentage}` are `(value, Kwargs, &State)`
  rather than `(value, &HashMap)`. They are `pub`, so calling them directly —
  rather than through a template — needs updating. Templates are unaffected.

- **`auth.jwt.location` is parsed strictly.** Its `Deserialize` is hand-written
  rather than `#[serde(untagged)]`, so it accepts exactly the documented shapes
  — a map, or a list of maps — and reports a real error for anything else
  instead of a generic "did not match any variant". Config that happened to
  parse through untagged fallback will now be rejected with a message naming
  the problem. The serialized form is unchanged.

- `bgworker::pg::get_jobs` returned `Result<Vec<Job>, sqlx::Error>` where the
  SQLite driver's returned `loco_rs::Result`. It now returns `loco_rs::Result`
  too. Callers using `?` in a Loco context are unaffected; code matching on
  `sqlx::Error` needs updating.

- `loco_gen::AppInfo` gains a `working_dir` field, so post-generation checks
  read the tree that was generated into rather than the process's current
  directory. Callers using `new_generator()` should pass `".".into()`.

- `loco_gen::Component::Scaffold` and `::Controller` gain a required `auth:
  bool` field, backing the new `--no-auth` / `--auth` flags. Code constructing
  these variants directly — rather than going through the CLI — must supply it.

- `loco_gen::DeploymentKind` and the CLI's `DeploymentKind` both gain a
  `Lambda` variant. Neither is `#[non_exhaustive]`, so an exhaustive `match`
  over either stops compiling until the arm is added.

- **`post_process` now runs before templates are loaded**, in both the
  on-disk and embedded view engines. A `build_with_post_process` closure can
  no longer inspect loaded templates — it registers into an empty engine — and
  anything a template calls must be registered by that closure, or template
  loading fails. This is what lets a custom filter be visible to the templates
  that use it; previously registration happened too late.

### Added

- **`--no-auth` on `generate scaffold`, `--auth` on `generate controller`.**
  Scaffolded routes take an `auth::JWT` extractor on all five handlers, which
  is the right default but had no opt-out and nothing said so — the first
  `curl` against a fresh scaffold answered 401 with no explanation, and the
  tutorial's own examples were among the casualties. The scaffold now prints
  which flavor it generated, and `--no-auth` emits public routes. A generated
  controller has no model to protect and stays public by default; `--auth` is
  its opt-in mirror, and it adjusts the generated request test to assert the
  route rejects anonymous callers rather than expecting 200.

  `cargo loco generate` now runs a best-effort `cargo fmt` afterwards, the way
  `loco new` already did. A Tera template cannot know where rustfmt would break
  a line — with the auth argument gone, three handler signatures fit on one —
  and a generated app runs `cargo fmt --check` in its own CI, so non-canonical
  output would have failed a user's build on code they did not write.
  A file that was not as rustfmt leaves it before gets the new lines and keeps
  its own order.
- **`cargo loco jobs retry`** moves failed jobs back to `queued` — with
  `--id <ID>` for one, or bare for all of them. No queue driver has automatic
  retry or backoff, so a failed job used to be terminal: `requeue`, the verb
  that sounds like the recourse, only rescues jobs a crashed worker stranded in
  `processing` and cannot touch a failed one. `run_at` is reset so a job that
  failed on a future-dated schedule runs now rather than when that time
  arrives. On the Redis provider a retried job is queued to `default`: the
  queue a job was submitted to is not recorded once it fails. The command says
  so when it retries anything, but operators running multiple named queues
  should know before they need it.
- The `loco` CLI now declares `rust-version = "1.94"`, matching the framework.
  `cargo install loco` on an older toolchain refuses up front with the required
  version instead of failing partway through a build.
- `QueueConfig::dangerously_flush()` is now public, for tests and tooling that
  need to empty a queue outright.
- **AWS Lambda deployment generator** — `cargo loco generate deployment lambda`
  writes a `src/bin/lambda.rs` entrypoint, adds `lambda_http`, and writes a
  `[package.metadata.lambda]` block so `cargo lambda build` and
  `cargo lambda deploy` need no flags. Loco's router is a `tower::Service` and
  so is the Lambda runtime, so the app runs unchanged; deployment is delegated
  to `cargo-lambda` rather than embedding an AWS SDK. HTTP only — workers and
  the scheduler do not fit Lambda's model.
  ([#1699](https://github.com/loco-rs/loco/issues/1699))

- **`AppContext::into_builder`** — the escape hatch `Hooks::after_context` was
  missing. `AppContext` is `#[non_exhaustive]`, so `AppContext { storage, ..ctx }`
  (the idiom the storage how-to showed) does not compile outside `loco-rs`, and
  rebuilding from `AppContext::builder` silently drops the mailer, queue
  provider, cache and shared store that boot had already attached.
  `ctx.into_builder().storage(..).build()` replaces one component and keeps the
  rest.
- **`loco_rs::schema::rename_column`**, alongside `add_column`/`remove_column`.
- **`PageResponse` is now `Serialize`/`Deserialize`.** The pagination how-to
  showed `format::json(res)` returning one straight from a handler, and printed
  the JSON body it produces; that could not compile, because the struct derived
  only `Debug`. The documented body is now pinned by a test.

### Security

- **`opendal` 0.57 → 0.58.1**, which moves `quick-xml` from `^0.39.3` to
  `^0.41.0` in the S3, Azure and GCS service crates. `quick-xml` below 0.41.0
  carries RUSTSEC-2026-0194 (quadratic time checking a start tag for duplicate
  attribute names) and RUSTSEC-2026-0195 (unbounded namespace-declaration
  allocation); both are denial of service, and both are `patched = [">= 0.41.0"]`.

  This reaches only apps that enable a cloud storage feature — `storage_aws_s3`,
  `storage_azure`, `storage_gcp`, all off by default — and the XML being parsed
  is the storage backend's own responses, so exploiting it means controlling
  what that endpoint returns. Narrow, but real if you point Loco at an
  S3-compatible endpoint you do not run.

  **This fix ships in 1.1.0, not in 1.0.x.** The 1.0.0 section below described
  the bump as if it had shipped there; it had not — 1.0.0 and 1.0.1 both went
  out pinning `opendal = "0.57"`. That text has been corrected. If you enabled a
  cloud storage feature on 1.0.0 or 1.0.1, upgrading to 1.1.0 is the fix.

### Fixed

- **On the SQLite queue driver, clearing the queue stopped it handing out jobs
  — permanently and silently.** `dequeue` claimed an advisory lock by updating
  a row in a second table, `sqlt_loco_queue_lock`, while `clear` deleted every
  row in that table. With the row gone the lock could never be acquired, so
  `dequeue` returned "no jobs" forever, with the jobs sitting right there. Any
  app configured with `queue.dangerously_flush: true` hit this on every boot —
  `converge` runs `setup` and then `clear` — so its workers never ran a single
  job. The existing test asserted the row count was zero afterwards, locking
  the bug in.

  The lock table is gone entirely. It was a hand-rolled stand-in for `BEGIN
  IMMEDIATE`, which is how SQLite itself takes the write lock before the
  `SELECT` that picks a job — a plain `BEGIN` defers it until the first write
  and leaves the read unprotected, which is the race the table existed to
  close. `initialize_database` drops `sqlt_loco_queue_lock` if it is still
  there, so upgrading needs no action. The mutual-exclusion guarantee is now
  covered by a test that runs concurrent dequeues and fails without the fix.

- **`examples/reference_spa` did not build for anyone but its author.** Its
  manifest pinned `loco-rs` to an absolute path on the maintainer's machine
  (`path = "/Users/…/loco"`) — the shape `LOCO_DEV_MODE_PATH` generates — so
  every other checkout failed with `failed to load manifest for dependency
  loco-rs`. It is `path = "../.."` now, and CI runs both examples' test suites,
  which is what caught it.

- **snipdoc overwrote the translated READMEs.** Each translation carries the
  same `<snip>` regions as `README.md`, so every injection run replaced the
  translated tagline, install comment and `loco new` transcript with the English
  source — and CI's `snipdoc check` then failed whenever a translator put their
  version back. The Spanish and Vietnamese READMEs had already lost theirs.
  `snipdoc-config.yml` now excludes the translated filenames from the walk, so
  only the canonical `README.md` is injected, and the two translations are
  restored to what their translators wrote.

- **On the Redis queue driver, a job vanished from every operator tool the
  moment it stopped being runnable.** `get_jobs` enumerated jobs by walking the
  queue and processing keys, but `complete_job` and `fail_job` both remove the
  id from the processing set and add it to no queue — so `jobs dump --status
  failed`, `jobs purge`, `clear_by_status` and `clear_jobs_older_than` all
  silently reported nothing for completed and failed jobs. It now enumerates the
  `job:*` keys, which are the record of a job's existence, and consults the
  processing sets only to tell a job a worker is holding from one still queued.
  The existing test could not catch this: it asserted inside
  `for job in &failed_jobs`, which passes on an empty list — and the list was
  always empty.
- **Test snapshots no longer break west of UTC.** `get_cleanup_date`'s
  timestamp rule ended in `\+\d{2}:\d{2}`, matching only a *positive* UTC
  offset. It is the only rule that consumes the offset, so on a machine west of
  UTC the timestamp fell through to the offset-less rules, which stop at the
  seconds — redacting to `DATE-03:00` instead of `DATE` and failing every
  snapshot carrying a timestamp. A freshly generated app therefore had a red
  test suite out of the box for everyone west of UTC, and had since 0.14.
  CI never caught it because GitHub runners are UTC.
  ([#1802](https://github.com/loco-rs/loco/pull/1802))
- **Every npm advisory in `website/` and the reference SPA is cleared**, and the
  `loco new` frontend template no longer pins `vite`/`@vitejs/plugin-react` to
  a floating `"latest"`. Its `react-router` floor moves to `^8.3.0`, below which
  a generated app resolves a version with an RSC-mode CSRF bypass.
- **Config templating is now YAML-safe** (`<%= ... %>` instead of `{{ ... }}`).
  `{` is a YAML flow-mapping indicator, so `port: {{ get_env(...) }}` was never
  valid YAML at rest — it only parsed because Loco's template pass rewrote the
  file first. Any tool reading the file *as YAML* (prettier, yaml-language-server,
  format-on-save) restructured it into `{ { ... } }` and broke startup.
  `<` is not a YAML indicator, so the new form is an ordinary string scalar:
  config files are valid YAML before rendering and survive formatting untouched.
  Three tag forms are supported — `<%= expr %>`, `<% stmt %>`, `<%# text %>`.
  **Not a breaking change:** legacy `{{ }}` still renders, with a deprecation
  warning. ([#1727](https://github.com/loco-rs/loco/issues/1727))
- **Environment variables in generated configs are no longer baked in at scaffold
  time.** Because the generator and the runtime shared the same `{{ }}` delimiters,
  several lookups in a newly generated app were evaluated by `loco new` and frozen
  into the file — so `PORT`, `BINDING`, `LOG_LEVEL`, `DB_LOGGING` and `MAILER_HOST`
  silently had no effect at runtime. Only the handful of lookups that were manually
  `{% raw %}`-escaped survived. The two layers now use distinct delimiters, so every
  lookup reaches runtime as intended (and the `{% raw %}` escaping is gone from the
  templates).

- **Generated apps pinned a `loco-rs` that could not read their own config.**
  `LOCO_VERSION` — the version requirement written into every generated
  `Cargo.toml` — still said `1.0`, so a fresh app resolved the newest published
  1.0.x, which renders the new `<%= ... %>` config delimiters literally and then
  fails to parse them: the app compiled and died at boot. The floor now tracks
  the release, enforced by a test.

  The reason it went stale is its own bug: `cargo xtask bump` maintains that
  constant, but its search pattern was pinned to the literal `"0.13"` and a
  pattern that matched nothing was a printed note rather than an error. Every
  release since 0.14 reported success while leaving the floor untouched. A
  no-match is now a failure, and each of the four version sites the tool
  rewrites is covered by a test that it still matches.

- **`config/production.yaml` was generated as a 0-byte file** — copied verbatim
  instead of rendered, since the CLI generator rewrite — and the generated
  `.gitignore` excluded it, so even a correct one would never have reached a
  server. Production is now a real template: backtraces off, `json` logs,
  `0.0.0.0` binding rather than loopback (unreachable from outside a container),
  and a connection pool that isn't the development default of one. The ignore
  rule is gone; secrets live in the environment, so the file is infrastructure
  and belongs in the repository. `local.yaml` stays ignored.

- **`doctor --production` checked the wrong environment and ran fewer checks.**
  The flag never selected an environment — it filtered checks while the config
  under test stayed whatever was ambient, and the default environment is
  `development`. On a server without `LOCO_ENV` set it reported a clean bill of
  health for the development database and never opened the production config.
  It is now a deprecated alias for `--environment production`, and production
  additionally checks settings that are harmless in development and not live: a
  loopback binding, `dangerously_truncate`/`dangerously_recreate`, a queue that
  flushes on startup, backtraces left on.

- **A generated migration that could not be registered reported success.**
  Through rrgen 0.5, a `before:` injection whose anchor line was absent was not
  an error — it rewrote the file unchanged and still printed `injected: …`. A
  `migration/src/lib.rs` without the `inject-above` comment therefore accepted
  the `mod` declaration and silently dropped the `Box::new(..)` registration:
  the migration compiled, never ran, so the table was never created, `db
  entities` correctly wrote nothing, and the first insert 500'd at runtime.

  Fixed at the source in **rrgen 0.6**, which Loco now requires: an injection
  that cannot find its anchor fails, naming the file, the pattern and the
  content it could not place, and the failed generation writes nothing at all —
  so restoring the anchor and re-running does the whole job. This covers every
  injecting generator, not just migrations: controllers, scaffolds, tasks and
  the frontend route table all inject the same way.

  Loco additionally fails generation if any migration in `migration/src/` is
  unregistered. That catches what an injection cannot see: a registration that
  went missing on an earlier run or by hand.

- **Generated apps are now booted, not just compiled, by the test suite.** The
  wizard matrix starts each generated app and requires `/_ping` and `/_health`
  to answer 200, in `development` and again in `production` — the environment
  nothing exercised. The three fixes above all shipped in states that a full
  green suite could not see, because nothing in the repository ever ran the
  artifact a user receives.

- **`loco-gen` no longer depends on Tera.** The dependency was unused; `rrgen`
  carries its own Tera 1, which coexists with Tera 2 without API contact.
- **`loco new --assets serverside --embedded-assets` produced an app that did
  not compile.** The embedded view engine was missing the
  `build_with_post_process` constructor that the generated view-engine
  initializer calls, so the two engines were not interchangeable. Both now
  expose the same constructors, and the wizard test matrix builds this
  combination end to end instead of only asserting on wizard settings.
- **Generated server-side apps now test their own view rendering.** A new
  `tests/views/` case renders the shipped Tera template through the real view
  engine, including the i18n `t()` function, so view-engine regressions surface
  in an app's own test suite rather than at boot.
- **Scaffolding a second resource broke the SPA build.** Every resource's pages
  are named `List`/`New`/`Show`/`Edit`, and the route injection imported them
  bare — so the second `generate scaffold` in an app injected a duplicate
  binding for all four names into `frontend/src/routes.tsx`. Imports are now
  aliased per resource (`List as PostsList`). Existing `routes.tsx` entries are
  your code and are untouched; new scaffolds emit the aliased form.
- **A custom foreign-key column name never reached the scaffold.**
  `user:references:admin_id` names the FK column explicitly and the migration
  honours it, but the DTO and controller derived `user_id` regardless and
  referenced a column the entity does not have.
- **`code:string!^` failed to parse.** Only one of the two flag suffixes was
  stripped, leaving `string!` as the type name and reporting an unknown base
  type the user never wrote. Both flags now parse in any order and in either
  position (`decimal_len!^:8:24` and `decimal_len:8:24^!` are the same column).
  `^` already implies non-null, so the combination is redundant — but it should
  not have been an error.
- **`Pager` could not deserialize its own output.** A serialize-only rename
  emitted `{"results": .., "pagination": ..}` while the deserializer looked for
  `info`, so the derived `Deserialize` — public API — failed with
  `missing field \`info\``. No wire format changed.
- **The legacy config-delimiter deprecation warning was unreachable.** It was a
  `tracing::warn!` emitted during `load_config`, which runs before
  `logger::init`, so no subscriber existed to receive it. It now goes to stderr,
  where config-time diagnostics belong.
- **The generated config shows how to move the JWT out of the header.**
  `auth.jwt.location` (cookie or query parameter) had no example in a generated
  app.
- **`auth.jwt.location` reports what is actually wrong with it.** The setting
  was an `#[serde(untagged)]` enum, so a misspelled `from: cookie`, a `Cookie`
  with no `name`, and a bare scalar all produced the identical `data did not
  match any variant of untagged enum JWTLocationConfig`. The inner error now
  propagates — `unknown variant \`cookie\`, expected one of \`Bearer\`,
  \`Query\`, \`Cookie\``. The accepted YAML and the serialized form are
  unchanged.
- **`generate migration Rename<Old>To<New>On<Table>` now generates a real
  migration** instead of a `todo!()` stub announced as ready to run. Adds
  `loco_rs::schema::rename_column`. When a name genuinely can't be inferred the
  stub remains — silently succeeding would record it as applied — but the
  generator now says it is unimplemented, that `db migrate` will panic, and
  which names it does understand.
- **The starter's tests no longer snapshot whole models.** Adding one column to
  `users` broke five generated tests at once, because they pinned an entire
  `users::Model` `Debug` dump. They snapshot the fields under test now, and
  assert the rest directly.
- **The generated `development.yaml` names a mail catcher and the `PORT`
  override.** The dev mailer targets `localhost:1025` with no `stub`, so mail
  failed unless something was listening and nothing said what; and every app
  defaults to port 5150, so a second one collides.
- **A missing database is documented as the one-way door it is.** `--db none`
  turns off `with-db`, and no generator reverses it; there is now a how-to with
  the exact procedure, and the clientside React/`ts-rs` mode — previously
  undocumented in full — has a guide of its own.


## 1.0.1 - 2026-07-31

A documentation and CLI-ergonomics patch. No behavior changes to the framework
runtime.

### Fixed

- **`generate scaffold`/`controller` no longer error on the old `--api` flag.**
  The 1.0 adaptive-generator rebuild removed the `--api`/`--html`/`--htmx`
  (and `-k/--kind`) flags — scaffold now auto-detects headless vs. clientside
  from `frontend/`, and controllers are always JSON API controllers — but the
  docs (including the *Your first app* tutorial) still showed `--api`, so
  copy-pasting them failed with `error: unexpected argument '--api' found`. The
  generators now accept the old flags for compatibility: `--api` is a no-op
  (it's the headless default) and `--html`/`--htmx` return a clear message
  pointing at the React SPA frontend that replaced server-rendered views.
  ([#1790](https://github.com/loco-rs/loco/issues/1790))
- **Docs resync.** Removed every reference to the removed scaffold/controller
  kind flags and the deleted `ScaffoldKind` enum / `mappings.json` across the
  tutorials, how-to guides, and CLI/generators reference; corrected the
  field-type reference to describe `loco-gen/src/column.rs` (including that
  `array:int` is now a 64-bit `BigInt` array, consistent with the scalar
  `int` → `i64` change).


## 1.0.0 - 2026-07-25

1.0.0 is the first stable Loco release — a single, intentionally-breaking
milestone. Its headline is the move to **Sea-ORM 2.0**, alongside first-class
LLM/agent support, priority queues, a broad dependency modernization, and a deep
hardening pass across the queue, storage, config, error, remote-IP, and
middleware subsystems. Follow the step-by-step
[0.16 → 1.0 upgrade guide](https://loco.rs/docs/extras/upgrades/).

### Breaking Changes

- **Sea-ORM 2.0 + sqlx 0.9.** Bump `sea-orm`/`sea-orm-migration` to **`2.0`**
  (app + `migration` crate), direct `sqlx` to `0.9`, update the Sea-ORM CLI, and
  regenerate entities. Raw-`Statement` calls gain a `_raw` suffix; runtime SQL
  strings need `AssertSqlSafe`. MSRV is **1.94** (sea-orm 2.0.0 declares it).
  (Adopted from the SeaQL fork and
  [#1698](https://github.com/loco-rs/loco/pull/1698).)
- **Generated primary/foreign keys are now 64-bit (BIGINT / `i64`).** Also the
  `int`/`unsigned` field types generate 64-bit columns. Only affects newly
  generated code; existing tables are untouched.
- **Priority queues — Redis backend change.** The Redis worker moved from Lists
  to Sorted Sets (ZSET) to support priority; **drain existing Redis queues before
  upgrading**. Postgres/SQLite auto-migrate a `priority` column (no action).
  ([#1693](https://github.com/loco-rs/loco/pull/1693))
- **`Worker::perform_later()` returns the job ID** (`Result<String>`), and
  `Queue::enqueue()` returns `Result<Option<String>>`. Existing
  `perform_later(...).await?;` keeps working. ([#1624](https://github.com/loco-rs/loco/pull/1624), fixes [#1623](https://github.com/loco-rs/loco/issues/1623))
- **`PageResponse<T>` exposes `meta: PagerMeta`** instead of flat
  `total_pages`/`total_items` (also carries `page`/`page_size`). ([#1685](https://github.com/loco-rs/loco/pull/1685), fixes [#1683](https://github.com/loco-rs/loco/issues/1683))
- **View engine:** use `engines::TeraView::build_with_post_process(...)` instead
  of `TeraView::build()?.post_process(...)` in `after_routes`.
- **Dependency majors:** `thiserror` 1→2, `tower` 0.4→0.5, `heck`→0.5,
  `byte-unit` 4→5, `ipnetwork` 0.20→0.21, `strum`→0.27, `redis` 0.31→1,
  `bb8-redis`→0.26, `opendal` 0.54→0.57; `serde_yaml`→`serde_yaml_ng`.
  Transitive for most apps.

  *(Correction, made while preparing 1.1.0: this entry previously read
  `opendal` 0.54→0.58.1 and credited this release with escaping
  RUSTSEC-2026-0194/0195. That was wrong — the note was edited into this
  section after the fact, while 1.0.0 and 1.0.1 both shipped `opendal = "0.57"`.
  The advisories are addressed in 1.1.0; see its Security section.)*
- Removed the dead `loco-cli` crate (superseded by `loco-new`, the published
  `loco` binary).
- **`ExtraDbInitializer` removed; use `MultiDbInitializer`.** The
  single-extra-connection initializer (`initializers.extra_db`, which layered a
  bare `Extension<DatabaseConnection>`) is gone. Use `MultiDbInitializer` with a
  one-entry `initializers.multi_db` map instead, and extract the connection with
  `Extension<MultiDb>` + `multi_db.get("<name>")`. This collapses two
  near-identical initializers into one named-connections abstraction.
- **`AppContext` is now `#[non_exhaustive]`.** Construct it with
  `AppContext::builder(environment, db, config)` (or `builder(environment,
  config)` without the `with-db` feature) followed by optional
  `.queue_provider(..)`/`.mailer(..)`/`.storage(..)`/`.cache(..)`/`.shared_store(..)`
  and `.build()`. Direct struct-literal construction and exhaustive pattern
  matches on `AppContext` from outside the crate no longer compile; field
  access (`ctx.db`, `ctx.config`, `State`/`FromRef` extraction) is unchanged.
  This makes future context fields non-breaking to add.
- **Storage `MirrorStrategy` and `BackupStrategy` merged into `ReplicatedStrategy`.**
  The two strategies were the same primary-plus-secondaries replication engine;
  they are now one `storage::strategies::replicated::ReplicatedStrategy` with a
  single `FailurePolicy` enum. Migrate: `MirrorStrategy::new(p, s, MirrorAll)` →
  `ReplicatedStrategy::mirror(p, s, FailurePolicy::FailIfAny)`;
  `BackupStrategy::new(p, s, BackupAll)` → `ReplicatedStrategy::backup(p, s,
  FailurePolicy::FailIfAny)`. Old `FailureMode` maps: `AllowMirrorFailure`/
  `AllowBackupFailure` → `AllowAll`, `AtLeastOneFailure` → `AllowSingleFailure`,
  `CountFailure(n)` → `FailAtFailures(n)`. Secondary writes for the former
  backup strategy now run concurrently (previously sequential); the collected
  errors and failure decision are unchanged.
- **Local storage driver no longer defaults its root to `/`.**
  `storage::drivers::local::new()` previously rooted the filesystem store at
  `/`, so any key — including one derived from user input — resolved against the
  whole disk (e.g. downloading key `etc/passwd` read `/etc/passwd`). It now roots
  at the current working directory. Apps that relied on absolute-path keys should
  switch to `local::new_with_prefix("/your/root")` to opt back into an explicit
  absolute root.
- **Background queue reworked into a `QueueProvider` adapter interface.** The
  `bgworker::Queue` enum (`Postgres`/`Sqlite`/`Redis`/`None`) is now a newtype
  over `Arc<dyn QueueProvider>`, so backends are pluggable (implement
  `QueueProvider` and wrap with `Queue::from_provider`). All existing methods
  (`enqueue`, `register`, `run`, `ping`, `cancel_jobs`, `clear_by_status`,
  `requeue`, …) keep the same signatures and behavior. Only two source-level
  changes affect callers: construct a no-op queue with `Queue::empty()` instead
  of `Queue::None`, and code that pattern-matched the enum variants (e.g.
  `Queue::Postgres(pool, ..)` to reach the raw pool) no longer compiles — use the
  provider methods instead.
- **Fallback middleware defaults to `404`.** When the built-in fallback is
  enabled without an explicit `code`, it now returns `404 Not Found` (matching
  its docs and the bundled not-found page) instead of `200 OK`. Apps that relied
  on the enabled fallback returning `200` must set `code: 200` explicitly. The
  file-based fallback is unaffected (`ServeFile` reports its own status).
- **`{env}.local.yaml` now deep-merges over `{env}.yaml`.** Previously the first
  existing file won and the other was ignored, so a `.local.yaml` had to restate
  the whole config. Both files are now layered with local precedence: mappings
  merge recursively; scalars and sequences in local replace the base value
  (sequences are not concatenated). Base keys now persist unless explicitly
  overridden.
- **More accurate HTTP status codes for errors.** `IntoResponse for Error`
  previously collapsed ~28 of 35 variants to `500`. `Model(EntityNotFound)` now
  returns `404`, `Model(EntityAlreadyExists)` returns `409`, model validation
  and form-body rejections return `4xx` (matching JSON rejections) instead of
  `500`. Genuinely-internal errors still return a generic `500`. Handlers that
  asserted on the old `500`s will observe the corrected codes.
- **`JWT::algorithm()` restricted to the HMAC family.** It now takes a new
  `loco_rs::auth::jwt::JWTAlgorithm` enum (`HS256`/`HS384`/`HS512`) instead of
  `jsonwebtoken::Algorithm`. Asymmetric algorithms — which could never work with
  Loco's shared base64 secret and silently produced broken tokens — are no longer
  representable.
- **`remote_ip` middleware rebuilt on `axum-client-ip`; `trusted_proxies`
  removed.** Previously this middleware walked `X-Forwarded-For` right-to-left,
  skipping any address in a configurable `trusted_proxies` CIDR list (or a
  built-in RFC-1918 + loopback list), so it could see through a chain of one or
  more trusted proxies. It now trusts exactly **one** configured source
  (`source: ClientIpSource`, default `RightmostXForwardedFor`) and does **no**
  CIDR filtering — for the default it takes the last comma-separated value of the
  last `X-Forwarded-For` header verbatim, private or not. Single reverse-proxy
  deployments are unaffected. **Multi-hop topologies (CDN → LB → ingress) must
  now configure their innermost hop to set the client IP (e.g. nginx
  `set_real_ip_from`/`real_ip_recursive`), or point `source` at a provider header
  (`CfConnectingIp`, `CloudFrontViewerAddress`, `XRealIp`, `ConnectInfo`, …).**
  Note: an old config's `trusted_proxies:` key is silently ignored (unknown
  field), so review `remote_ip` before upgrading — this is a silent
  security-relevant behavior change, not a load error. The `RemoteIP` extractor
  and its `Display` output are unchanged.
- **`auth_jwt` feature renamed to `auth`.** Update `features = ["auth_jwt"]` → `["auth"]`
  (it gates JWT auth and the `ApiToken` extractor, as before).
- **Background-queue features collapsed.** `bg_pg`/`bg_sqlt` → `worker`
  (Postgres+SQLite; free once `sqlx` is compiled), `bg_redis` → `worker_redis`
  (adds `dep:redis`). `default` now has `worker` (not Redis). A Redis queue needs
  `worker_redis`; the queue backend is selected at runtime by `queue.kind`.
- **The `integration_test` feature is removed.** It had no `#[cfg]` reference
  anywhere in the tree, so enabling it never did anything — but it was a
  declared feature of released 0.16.x, so `features = ["integration_test"]` in
  a dependent's `Cargo.toml` now fails to resolve. Delete the entry.
- **Mailer `Template::new(dir)` now returns `Result`** (call `Template::new(dir)?`).
  Email templates render through a full Tera instance so they support inheritance
  and shared templates. Standard usage via `Mailer::mail_template` is unchanged.
  ([#1694](https://github.com/loco-rs/loco/pull/1694))
- **`Vars::cli_arg` returns `Result<&str>`** (was `Result<&String>`). Callers that
  relied on `&String` (e.g. `.clone()` into a `String`) should use `.to_owned()`.
  ([#1732](https://github.com/loco-rs/loco/pull/1732))

### Added

- **First-class LLM / agent support.** Root `AGENTS.md` teaches agents to build
  Loco apps; `llms.txt` / `llms-full.txt` are served from the site
  (llmstxt.org). Every `loco new` app ships an app-level `AGENTS.md`.
- **Priority queues** with `Worker::perform_later_with_priority(...)`; mailer
  jobs default to priority `100`. ([#1693](https://github.com/loco-rs/loco/pull/1693))
- **Mailer implicit TLS (SMTPS / port 465)** via `mailer.smtp.tls`. ([#1774](https://github.com/loco-rs/loco/pull/1774), fixes [#1773](https://github.com/loco-rs/loco/issues/1773))
- **Run the scheduler without a worker** — `--scheduler` flag +
  `StartMode::ServerAndScheduler`/`WorkerAndScheduler`. ([#1742](https://github.com/loco-rs/loco/pull/1742), fixes [#1737](https://github.com/loco-rs/loco/issues/1737))
- Email headers support in the mailer ([#1700](https://github.com/loco-rs/loco/pull/1700)).
- **Multi-recipient emails.** `Mailer::mail_multi` / `mail_template_multi` and the
  `MultiEmail` / `MultiArgs` types send one email to multiple To/CC/BCC
  recipients (processed by a dedicated `MultiMailerWorker`). ([#1764](https://github.com/loco-rs/loco/pull/1764))
- **Email template inheritance & shared templates.** Mailer templates support
  Tera `{% extends %}` / `{% block %}` and can share a common layout via
  `Mailer::mail_template_with_shared` / `Template::new_with_shared`. `loco generate
  mailer` now scaffolds a `src/mailers/shared/` base layout that the welcome
  template extends. ([#1694](https://github.com/loco-rs/loco/pull/1694))
- "Create user" task ([#1670](https://github.com/loco-rs/loco/pull/1670)).
- `UuidUniqWithDefault` and `UuidWithDefault` types ([#1642](https://github.com/loco-rs/loco/pull/1642)).
- Allow overriding a secure header ([#1659](https://github.com/loco-rs/loco/pull/1659)).
- **`Mailer::deliver_now` / `mail_template_now` for synchronous sends.**
  Complements `Mailer::mail`/`mail_template` (which enqueue via the background
  worker, like Rails `deliver_later`) with an inline send that bypasses the
  queue (Rails `deliver_now`).
- **`MiddlewareStackExt` for surgical middleware-stack edits.** Inside
  `Hooks::middlewares`, tweak the default stack instead of rebuilding it:
  `stack.insert_before("cors", ..)`, `.insert_after(..)`, `.replace(..)`, and
  `.delete("logger")` — matched by middleware name (Rails'
  `config.middleware.insert_before`/`delete`). Available via the prelude.
- **Optional JWT extraction.** `JWT` now implements `OptionalFromRequestParts`,
  so a handler can take `Option<JWT>` to serve authenticated and anonymous
  callers from one endpoint (`Some` when a valid token is present, `None`
  otherwise).
- **Ergonomic verb-explicit route methods.** `Routes` now has `get`/`post`/
  `put`/`delete`/`patch`/`head`/`options`/`trace` builder methods —
  `Routes::new().get("/ping", ping)` alongside the existing
  `.add("/ping", get(ping))`. They record the HTTP verb directly (exact
  `cargo loco routes` output without relying on the debug-format regex).
  Purely additive; `add` is unchanged.
- **Opt-in background-job reaper (visibility timeout).** Each queue backend's
  config accepts a `reaper: { age_minutes, interval_seconds }` block. When set,
  the worker periodically requeues jobs stranded in `Processing` (e.g. by a
  crashed worker) back to `Queued`, instead of requiring a manual
  `cargo loco jobs requeue`. Disabled by default — existing behavior is unchanged.
- **TLS to managed Postgres and Redis.** Postgres TLS works via the connection
  URL (`sslmode=require`, `sslrootcert=...`) with no feature flag, and a new
  `redis_tls` feature enables `rediss://` for both the queue and cache Redis
  backends (webpki roots, pure-Rust `ring` provider — no C toolchain). New
  how-to: "Connect to Postgres and Redis over TLS". ([#1191](https://github.com/loco-rs/loco/issues/1191), [#1341](https://github.com/loco-rs/loco/issues/1341))
- **Typed, streaming `db::dump::<A>()`** — counterpart to `db::seed::<A>()` that
  streams rows through their entity `Model` straight to disk (memory bounded to
  a single row) with full type fidelity. New `Hooks::dump` (default dumps every
  table; override it to call `db::dump` per entity) backs `cargo loco db seed
  --dump`. ([#1691](https://github.com/loco-rs/loco/issues/1691))
- **`logger::init_layer` / `logger::init_env_filter` are now public** building
  blocks, so an app overriding `Hooks::init_logger` can reuse Loco's formatting
  and filter policy while adding its own layers (e.g. `tracing-flame`, OTLP).
  ([#1753](https://github.com/loco-rs/loco/issues/1753))

### Changed

- Wrap `TeraView` in `Arc` to reduce runtime memory usage ([#1703](https://github.com/loco-rs/loco/pull/1703)).
- Refactor users model to reuse `find_by_api_key` in `Authenticable` ([#1706](https://github.com/loco-rs/loco/pull/1706)).
- Split error detail generic parameters ([#1709](https://github.com/loco-rs/loco/pull/1709)).
- Update `loco-new` for the new Rhai version ([#1704](https://github.com/loco-rs/loco/pull/1704)).
- Replaced hand-rolled `Cargo.lock` parsing with the `cargo-lock` crate; retired
  `duct_sh`.
- **`Error` → HTTP-status mapping is now exhaustive.** The `IntoResponse for
  Error` match dropped its trailing `_ => 500` wildcard: every variant (and every
  nested `ModelError` variant) is now classified explicitly, so adding a new
  error variant is a compile error until its status is chosen — it can no longer
  silently default to `500`. The `Error` enum is also reorganized into
  client-facing vs internal/infra regions. Behavior is unchanged (all infra
  errors still map to `500`); no variant was renamed, so existing code is
  unaffected.
- **Rust edition 2024.** `loco-rs`, `loco-gen`, `xtask`, and the `loco` new-app
  generator now compile on edition 2024 (MSRV floor unchanged at 1.94; edition
  2024 needs ≥ 1.85). Editions are per-crate, so apps depending on Loco need not
  change. Newly generated apps stay on edition 2021 for now.
- Deduplicated the Postgres and SQLite background-queue providers: the shared
  `Job`/`JobRegistry`/`RunOpts` now live in one module behind a `Driver` trait
  (internal refactor, no behavior or API-path change).
- In-memory cache now uses `moka::future::Cache` instead of wrapping the
  synchronous cache behind `#[async_trait]` (removes a sync-behind-async smell;
  no API change).
- Cookie token extraction now uses `axum_extra`'s `Cookie::value()` instead of
  hand-parsing the cookie string (byte-identical behavior).
- Internal de-duplication pass (no public-API-path or behavior change unless
  noted): the response helpers in `format` are now single-sourced through
  `RenderBuilder`; the `JWT`/`JWTWithUser` extractors share one validate/decode
  helper; the six validate extractors are generated from shared decoder fns +
  two error-tier macros; the byte-identical `Job` struct is shared across the
  SQL and Redis queue backends; the twin `cli::main` functions share one
  `dispatch_common`; and duplicate env-var name constants were removed.
- `format`'s two response paths were converged onto axum's canonical behavior:
  `RenderBuilder::json` and `RenderBuilder::redirect_with_header_key` are now
  infallible with respect to bad input (they return a `500` response, matching
  `axum::Json` / `axum::response::Redirect`) instead of returning `Err`.

### Fixed

- **`db seed --dump` datetime round-trip on SQLite.** Loco's timestamptz columns
  default to `CURRENT_TIMESTAMP`, which SQLite stores as space-separated text
  (`"YYYY-MM-DD HH:MM:SS"`); dumps captured that verbatim and then failed
  chrono's RFC3339 parse on re-seed (`Json("premature end of input")`). Dumps now
  normalize such datetimes to RFC3339 (already-RFC3339 text is untouched).
  ([#1736](https://github.com/loco-rs/loco/issues/1736), [#1691](https://github.com/loco-rs/loco/issues/1691))
- `cargo fmt` error in `loco-new` ([#1669](https://github.com/loco-rs/loco/pull/1669)).
- UUID pattern in form field generation ([#1665](https://github.com/loco-rs/loco/pull/1665)).
- Clippy warnings for recent Rust ([#1705](https://github.com/loco-rs/loco/pull/1705)).
- Add tests for the auth extractor ([#1671](https://github.com/loco-rs/loco/pull/1671)).
- **Postgres/SQLite queue backends now behave consistently.** Two divergences
  between the Postgres and SQLite job backends are fixed: (1) `enqueue` on
  Postgres previously *swallowed* a tag-serialization error (storing `tags =
  null`); it now propagates the error like SQLite. (2) `complete_job` without a
  repeat interval on Postgres stamped `run_at = NOW()` on the completed row while
  SQLite left it untouched; Postgres now leaves `run_at` as-is, matching SQLite
  (the interval path still reschedules `run_at` on both). The shared `to_job` row
  mapper is now single-sourced across both backends.
- **Storage mirror fan-out no longer stops at the first failing secondary.**
  `rename`, `copy`, and `upload_stream` checked the failure mode *inside* the
  secondary loop and returned early on the first failure, silently leaving later
  mirrors stale (`upload`/`delete` were already correct). All five mutating
  methods now share one helper that attempts every secondary (concurrently) and
  applies the failure mode once.
- **Postgres `BOOLEAN` columns are no longer dropped from `dump_tables`.** The
  decode probe chain had no `bool` arm, so PG booleans (which don't fall back to
  the numeric arms like SQLite's integer-backed booleans) were silently omitted.
- **`Hooks::on_shutdown` now runs in worker-only start modes.** `WorkerOnly` and
  `WorkerAndScheduler` bypassed `H::serve` (the hook's only caller); the shutdown
  hook is now invoked on their shutdown path too.
- **Postgres admin/maintenance URI is derived with the `url` crate.** Building it
  via `db_uri.replace(db_name, "/postgres")` corrupted the URI when the database
  name also appeared in the host or credentials.
- **Foreign-key names are normalized consistently.** `reference_id` received a
  normalized table name in `create_table` but raw names in
  `add_reference`/`remove_reference`, so irregular plurals produced mismatched FK
  column/constraint names between creation and later add/remove.
- `ViewEngine` extractor now rejects gracefully (HTTP `500`) when the opt-in Tera
  layer is absent, instead of declaring `Infallible` and then panicking.
- `cargo loco routes` lists every HTTP verb of a multi-method route (route
  introspection previously reported only the first).
- Removed a fossilized 3-second `sleep` on every Redis queue boot (a leaked
  test-isolation artifact; Postgres/SQLite had no equivalent).
- Password redaction in test snapshots (`cleanup_user_model`) now targets the
  quoted value precisely; the previous pattern had a degenerate quantifier that
  swallowed the field following `password`.
- Postgres test-database cleanup now completes synchronously (a joined worker
  thread) instead of a fire-and-forget task, so parallel test runs no longer
  leak databases; `PostgresTest` also builds its connection strings with the
  `url` crate rather than a corruption-prone substring replace.
- `RenderBuilder::template` now threads the builder's chained `status`/`header`/
  `etag`/`cookies` through to the response; it previously delegated to the free
  `html()` and silently dropped them.
- `llms.txt`: two `Core concepts` links pointed at doc pages that don't exist
  (`the-app/configuration/`, `the-app/testing/`); repointed to the sections that
  actually document them. A new `cargo xtask llms-check` CI step now verifies the
  curated LLM docs against the docs tree so these links can't drift silently.

### Removed

- **`Error` enum narrowing.** Removed four low-value/dependency-leaking variants
  that all mapped to HTTP 500 and were never matched: `Error::EnvVar`,
  `Error::SemVer`, `Error::TaskJoinError`, and `Error::Hash` (hashing errors now
  surface as `Error::Message`). `Error` remains `#[non_exhaustive]`, so exhaustive
  matches already require a wildcard arm and are unaffected.
- Deleted shipped-but-dead code: the never-compiled
  `controller/middleware/_archive/content_etag.rs` module and a commented-out
  block of backtrace-blocklist regexes.

## v0.16.4 
- Feat: decouple JWT authentication from database dependency. [https://github.com/loco-rs/loco/pull/1546](https://github.com/loco-rs/loco/pull/1546)
- Fix: add sqlx dependency to with-db feature. [https://github.com/loco-rs/loco/pull/1557](https://github.com/loco-rs/loco/pull/1557)
- Remove the deprecated `--link` generate command and fix the table name creation. [https://github.com/loco-rs/loco/pull/1556](https://github.com/loco-rs/loco/pull/1556)
- Support underscore for migration join table. [https://github.com/loco-rs/loco/pull/1562](https://github.com/loco-rs/loco/pull/1562)
- Fix: resolve deployment CLI argument parsing issue. [https://github.com/loco-rs/loco/pull/1566](https://github.com/loco-rs/loco/pull/1566)
- Add database enum support (Postgres only). [https://github.com/loco-rs/loco/pull/1593](https://github.com/loco-rs/loco/pull/1568)
- Remove duplicated #[async_trait::async_trait]. [https://github.com/loco-rs/loco/pull/1593](https://github.com/loco-rs/loco/pull/1572)
- Clippy fixes for Rust 1.89. [https://github.com/loco-rs/loco/pull/1593](https://github.com/loco-rs/loco/pull/1593)
- Improvement: do not hot-reload unless files have changed. [https://github.com/loco-rs/loco/pull/1552](https://github.com/loco-rs/loco/pull/1552)
- Feat: add --without-tz flag for controlling timestamp generation. [https://github.com/loco-rs/loco/pull/1592](https://github.com/loco-rs/loco/pull/1592)
- Support extra fields when generating the join table migration. [https://github.com/loco-rs/loco/pull/1595](https://github.com/loco-rs/loco/pull/1595)
- Convert validator to trait-based API (add ValidatorTrait, keep derive adapter, update docs). [https://github.com/loco-rs/loco/pull/1597](https://github.com/loco-rs/loco/pull/1597)
- Rename dockerfile to Dockerfile. [https://github.com/loco-rs/loco/pull/1574](https://github.com/loco-rs/loco/pull/1574)
- Enable edit CORS expose headers. [https://github.com/loco-rs/loco/pull/1599](https://github.com/loco-rs/loco/pull/1599)
- Adding new imports about multipart. [https://github.com/loco-rs/loco/pull/1600](https://github.com/loco-rs/loco/pull/1600)
- Adding readiness default endpoint. [https://github.com/loco-rs/loco/pull/1563](https://github.com/loco-rs/loco/pull/1563)
- Add Route methods to make collecting and nesting easier. [https://github.com/loco-rs/loco/pull/1608](https://github.com/loco-rs/loco/pull/1608)
- Add streaming support for both download and upload. [https://github.com/loco-rs/loco/pull/1610](https://github.com/loco-rs/loco/pull/1610)
- Fix Clippy for Rust 1.90. [https://github.com/loco-rs/loco/pull/1630](https://github.com/loco-rs/loco/pull/1630)
- Loco CLI: Update rhai version. [https://github.com/loco-rs/loco/pull/1631](https://github.com/loco-rs/loco/pull/1631)


## v0.16.3
- Support nullable foreign keys with `references?` syntax. [https://github.com/loco-rs/loco/pull/1544](https://github.com/loco-rs/loco/pull/1544)
- **HOTFIX**: **Breaking changes** Fixed a critical issue introduced in version `v0.16.2` that caused `cargo build --release` to fail after merging #1540. [https://github.com/loco-rs/loco/pull/1551](https://github.com/loco-rs/loco/pull/1551)
- Add an API to re-send verification mail. [https://github.com/loco-rs/loco/pull/1456](https://github.com/loco-rs/loco/pull/1456)
- Adding to ci cargo build --release. [https://github.com/loco-rs/loco/pull/1553](https://github.com/loco-rs/loco/pull/1553)

### Breaking Changes

In file `src/initializers/view_engine.rs`, modify the method `after_routes`:

Before

```rust
async fn after_routes(&self, router: AxumRouter, _ctx: &AppContext) -> Result<AxumRouter> {
	#[allow(unused_mut)]
	let mut tera_engine = engines::TeraView::build()?;
	if std::path::Path::new(I18N_DIR).exists() {
		let arc = ArcLoader::builder(&I18N_DIR, unic_langid::langid!("en-US"))
			.shared_resources(Some(&[I18N_SHARED.into()]))
			.customize(|bundle| bundle.set_use_isolating(false))
			.build()
			.map_err(|e| Error::string(&e.to_string()))?;
		#[cfg(debug_assertions)]
		tera_engine
			.tera
			.lock()
			.expect("lock")
			.register_function("t", FluentLoader::new(arc));

		#[cfg(not(debug_assertions))]
		tera_engine
			.tera
			.register_function("t", FluentLoader::new(arc));
		info!("locales loaded");
	}

	Ok(router.layer(Extension(ViewEngine::from(tera_engine))))
}
```

After (use `post_process` to add i18n initialization code)

```rust
async fn after_routes(&self, router: AxumRouter, _ctx: &AppContext) -> Result<AxumRouter> {
	let tera_engine = if std::path::Path::new(I18N_DIR).exists() {
		let arc = std::sync::Arc::new(
			ArcLoader::builder(&I18N_DIR, unic_langid::langid!("en-US"))
				.shared_resources(Some(&[I18N_SHARED.into()]))
				.customize(|bundle| bundle.set_use_isolating(false))
				.build()
				.map_err(|e| Error::string(&e.to_string()))?,
		);
		info!("locales loaded");

		engines::TeraView::build()?.post_process(move |tera| {
			tera.register_function("t", FluentLoader::new(arc.clone()));
			Ok(())
		})?
	} else {
		engines::TeraView::build()?
	};

	Ok(router.layer(Extension(ViewEngine::from(tera_engine))))
}
```
## v0.16.2
- Update auth import in the Authentication document. [https://github.com/loco-rs/loco/pull/1531](https://github.com/loco-rs/loco/pull/1531)
- Adding cache control header to the static asset middleware. [https://github.com/loco-rs/loco/pull/1535](https://github.com/loco-rs/loco/pull/1535)
- Fix borrow checker when sending config to handle_job_command when feature with-db is off. [https://github.com/loco-rs/loco/pull/1536](https://github.com/loco-rs/loco/pull/1536)
- feat: add initializer health checks to doctor command. [https://github.com/loco-rs/loco/pull/1537](https://github.com/loco-rs/loco/pull/1537)
- Update shuttle template to 0.56. [https://github.com/loco-rs/loco/pull/1518](https://github.com/loco-rs/loco/pull/1518)
- Encapsulate post-processing into Tera engine creation. [https://github.com/loco-rs/loco/pull/1540](https://github.com/loco-rs/loco/pull/1540)
- Adding QueryValidateWithMessage. [https://github.com/loco-rs/loco/pull/1521](https://github.com/loco-rs/loco/pull/1521)
- Add S3 driver with credentials and endpoint support. [https://github.com/loco-rs/loco/pull/1539](https://github.com/loco-rs/loco/pull/1539)

## v0.16.1
- fix clippy result_large_err. [https://github.com/loco-rs/loco/pull/1496](https://github.com/loco-rs/loco/pull/1496)
- chore: remove async-std. [https://github.com/loco-rs/loco/pull/1492](https://github.com/loco-rs/loco/pull/1492)
- fix: Bump shuttle version to 0.55.0. [https://github.com/loco-rs/loco/pull/1488](https://github.com/loco-rs/loco/pull/1488)
- Change the Docker building image to 1.87. [https://github.com/loco-rs/loco/pull/1475](https://github.com/loco-rs/loco/pull/1475)
- Fix Clippy warnings for Rust 1.88 stable. [https://github.com/loco-rs/loco/pull/1519](https://github.com/loco-rs/loco/pull/1519) 
- Remove Migrator from boot_test_* doc comments. [https://github.com/loco-rs/loco/pull/1512](https://github.com/loco-rs/loco/pull/1512) 
- fix: use rust-lld linker on Windows. [https://github.com/loco-rs/loco/pull/1508](https://github.com/loco-rs/loco/pull/1508) 
- Fix precompressed in static assets. [https://github.com/loco-rs/loco/pull/1524](https://github.com/loco-rs/loco/pull/1524) 
- Support multiple JWT locations. [https://github.com/loco-rs/loco/pull/1497](https://github.com/loco-rs/loco/pull/1497) 

## v0.16.0

**Note:** For detailed upgrade steps for breaking changes, see the [upgrade guide](https://loco.rs/docs/extras/upgrades/#upgrade-from-0-15-x-to-0-16-x).

- chore: improve readability and performance by using map_err in Model. [https://github.com/loco-rs/loco/pull/1311](https://github.com/loco-rs/loco/pull/1311)
- Allow testing the controller by passing a cookie. [https://github.com/loco-rs/loco/pull/1326](https://github.com/loco-rs/loco/pull/1326)
- Support BigInt in the scaffold Array. [https://github.com/loco-rs/loco/pull/1304](https://github.com/loco-rs/loco/pull/1304)
- Add `escape` Tera function to the scaffold list template. [https://github.com/loco-rs/loco/pull/1337](https://github.com/loco-rs/loco/pull/1337)
- Return a specific error when logging in with a non-existent email. [https://github.com/loco-rs/loco/pull/1336](https://github.com/loco-rs/loco/pull/1336)
- Return a specific error when trying to verify with an invalid token. [https://github.com/loco-rs/loco/pull/1340](https://github.com/loco-rs/loco/pull/1340)
- Clippy 1.86. [https://github.com/loco-rs/loco/pull/1353](https://github.com/loco-rs/loco/pull/1353)
- Fix the DB creation. [https://github.com/loco-rs/loco/pull/1352](https://github.com/loco-rs/loco/pull/1352)
- YAML responses. [https://github.com/loco-rs/loco/pull/1360](https://github.com/loco-rs/loco/pull/1360)
- Swap to the validators' built-in email validation. [https://github.com/loco-rs/loco/pull/1359](https://github.com/loco-rs/loco/pull/1359)
- Cancellation tokens for the Postgres and SQLite background workers. [https://github.com/loco-rs/loco/pull/1365](https://github.com/loco-rs/loco/pull/1365)
- docs: testing auth routes. [https://github.com/loco-rs/loco/pull/1303](https://github.com/loco-rs/loco/pull/1303)
- Add comprehensive tests for the task module. [https://github.com/loco-rs/loco/pull/1386](https://github.com/loco-rs/loco/pull/1386)
- Add comprehensive test coverage for the data module. [https://github.com/loco-rs/loco/pull/1387](https://github.com/loco-rs/loco/pull/1387)
- Add validator extractors test suite. [https://github.com/loco-rs/loco/pull/1388](https://github.com/loco-rs/loco/pull/1388)
- **Breaking changes** Replace sidekiq job management: existing Redis jobs incompatible. [https://github.com/loco-rs/loco/pull/1384](https://github.com/loco-rs/loco/pull/1384)
- **Breaking changes** Add generic type support to the Cache API: cache method calls need type parameters. [https://github.com/loco-rs/loco/pull/1385](https://github.com/loco-rs/loco/pull/1385)
- Adding cache redis driver + configuration instead of enabling from code. [https://github.com/loco-rs/loco/pull/1389](https://github.com/loco-rs/loco/pull/1389)
- Ability to configure pragma for SQLite. [https://github.com/loco-rs/loco/pull/1346](https://github.com/loco-rs/loco/pull/1346)
- **Breaking changes** swap to validators builtin email validation: custom email validator syntax changed. [https://github.com/loco-rs/loco/pull/1359](https://github.com/loco-rs/loco/pull/1359)
- Optimize worker tag filtering string handling. [https://github.com/loco-rs/loco/pull/1396](https://github.com/loco-rs/loco/pull/1396)
- Add test coverage for db.rs. [https://github.com/loco-rs/loco/pull/1400](https://github.com/loco-rs/loco/pull/1400)
- Allow storage of arbitrary custom objects in AppContext. [https://github.com/loco-rs/loco/pull/1404](https://github.com/loco-rs/loco/pull/1404)
- Improve deployment generator CLI. [https://github.com/loco-rs/loco/pull/1413](https://github.com/loco-rs/loco/pull/1413)
- Move auth and validate to the extractor folder. [https://github.com/loco-rs/loco/pull/1414](https://github.com/loco-rs/loco/pull/1414)
- Hot reload on extended Tera templates. [https://github.com/loco-rs/loco/pull/1416](https://github.com/loco-rs/loco/pull/1416)
- **Breaking changes** Update the `init_logger` to use `AppContext` instead of config: function signature changed. [https://github.com/loco-rs/loco/pull/1418](https://github.com/loco-rs/loco/pull/1418)
- Support embedded assets. [https://github.com/loco-rs/loco/pull/1427](https://github.com/loco-rs/loco/pull/1427)
- **Removed dependencies:**
  - [`hyper`](https://github.com/loco-rs/loco/pull/1430)
  - [`thousands`](https://github.com/loco-rs/loco/pull/1431)
  - [`cfg-if`](https://github.com/loco-rs/loco/pull/1432)
  - [`reqwest`](https://github.com/loco-rs/loco/pull/1434)
  - [`serde_variant`](https://github.com/loco-rs/loco/pull/1493)

* **Dependency updates:**
  - Bumped [`tokio`] to `1.45` and [`tokio-util`] to `0.7` ([#1435](https://github.com/loco-rs/loco/pull/1435))
  - Bumped [`colored`] to `3.0` ([#1437](https://github.com/loco-rs/loco/pull/1437))
  - Bumped [`rand`] to `0.9` ([#1439](https://github.com/loco-rs/loco/pull/1439))
  - Bumped [`duct`] to `1.0` ([#1438](https://github.com/loco-rs/loco/pull/1438))
  - Bumped [`redis`] to `0.31`, [`bb8`] to `0.9`, and [`bb8-redis`] to `0.23` ([commit `7e7be`](https://github.com/loco-rs/loco/commit/7e7bebe15f74c377c93d979aab41c52eb871d667))
  - Updated Loco template crates ([#1440](https://github.com/loco-rs/loco/pull/1440))

- Support custom flags from `sea-orm entity`. [https://github.com/loco-rs/loco/pull/1442](https://github.com/loco-rs/loco/pull/1442)
- Better `loco new` cleanup folders. [https://github.com/loco-rs/loco/pull/1429](https://github.com/loco-rs/loco/pull/1429)
- Remove legacy mailer derive macro code. [https://github.com/loco-rs/loco/pull/1472](https://github.com/loco-rs/loco/pull/1472)
- Make extract_token and get_jwt_from_config fn public. [https://github.com/loco-rs/loco/pull/1495](https://github.com/loco-rs/loco/pull/1495)

## v0.15.0

- Added total_items to pagination view & response. [https://github.com/loco-rs/loco/pull/1197](https://github.com/loco-rs/loco/pull/1197)
- Flatten (de)serialization of custom user claims. [https://github.com/loco-rs/loco/pull/1159](https://github.com/loco-rs/loco/pull/1159)
- Updated validator to 0.20. [https://github.com/loco-rs/loco/pull/1199](https://github.com/loco-rs/loco/pull/1199)
- Scaffold v2. [https://github.com/loco-rs/loco/pull/1209](https://github.com/loco-rs/loco/pull/1209)
- Fix generator Docker deployment to support both server-side and client-side rendering. [https://github.com/loco-rs/loco/pull/1227](https://github.com/loco-rs/loco/pull/1227)
- Docs: num_workers worker configuration. [https://github.com/loco-rs/loco/pull/1242](https://github.com/loco-rs/loco/pull/1242)
- Smoother model validations. [https://github.com/loco-rs/loco/pull/1233](https://github.com/loco-rs/loco/pull/1233)
- Docs: num_workers worker configuration. [https://github.com/loco-rs/loco/pull/1242](https://github.com/loco-rs/loco/pull/1242)
- Ignore SQLite WAL and SHM files and update Cargo watch crate docs. [https://github.com/loco-rs/loco/pull/1254](https://github.com/loco-rs/loco/pull/1254)
- Remove fs-err crate. [https://github.com/loco-rs/loco/pull/1253](https://github.com/loco-rs/loco/pull/1253)
- Allows to run scheduler as part of cargo loco start. [https://github.com/loco-rs/loco/pull/1247](https://github.com/loco-rs/loco/pull/1247)
- Added prefix and route nesting to AppRoutes. [https://github.com/loco-rs/loco/pull/1241](https://github.com/loco-rs/loco/pull/1241)
- Replace hyper crate with axum. [https://github.com/loco-rs/loco/pull/1258](https://github.com/loco-rs/loco/pull/1258)
- Remove mime crate. [https://github.com/loco-rs/loco/pull/1256](https://github.com/loco-rs/loco/pull/1256)
- Support async tests. [https://github.com/loco-rs/loco/pull/1237](https://github.com/loco-rs/loco/pull/1237)
- Change job queue status from cli. [https://github.com/loco-rs/loco/pull/1228](https://github.com/loco-rs/loco/pull/1228)
- Handle panics in queue worker. [https://github.com/loco-rs/loco/pull/1274](https://github.com/loco-rs/loco/pull/1274)
- Schema with defaults. [https://github.com/loco-rs/loco/pull/1273](https://github.com/loco-rs/loco/pull/1273)
- Add data subsystem. [https://github.com/loco-rs/loco/pull/1267](https://github.com/loco-rs/loco/pull/1267)
- Add "endpoint" arg to azure storage builder.[https://github.com/loco-rs/loco/pull/1317](https://github.com/loco-rs/loco/pull/1317)
- Improve readability and performance by using map_err in Model. [https://github.com/loco-rs/loco/pull/1311](https://github.com/loco-rs/loco/pull/1311)

### Breaking Changes

In module `loco_rs::auth::jwt` in struct `JWT`, the impl method `generate_token` signature has changed.
Migration:

Before

```rust
jwt.generate_token(&expiration, pid.clone(), None);
```

After

```rust
jwt.generate_token(expiration, pid.clone(), Map::new());
//                 ^ no "&"                 ^ serde_json::map (doesn't allocate in constructor)
```

## v0.14.1

- Fix: bump shuttle to 0.51.0. [https://github.com/loco-rs/loco/pull/1169](https://github.com/loco-rs/loco/pull/1169)
- Return 422 status code for JSON rejection errors. [https://github.com/loco-rs/loco/pull/1173](https://github.com/loco-rs/loco/pull/1173)
- Address clippy warnings for Rust stable 1.84. [https://github.com/loco-rs/loco/pull/1168](https://github.com/loco-rs/loco/pull/1168)
- Bump shuttle to 0.51.0. [https://github.com/loco-rs/loco/pull/1169](https://github.com/loco-rs/loco/pull/1169)
- Return 422 status code for JSON rejection errors. [https://github.com/loco-rs/loco/pull/1173](https://github.com/loco-rs/loco/pull/1173)
- Return json validation details response. [https://github.com/loco-rs/loco/pull/1174](https://github.com/loco-rs/loco/pull/1174)
- Fix example command after generating schedule. [https://github.com/loco-rs/loco/pull/1176](https://github.com/loco-rs/loco/pull/1176)
- Fixed independent features. [https://github.com/loco-rs/loco/pull/1177](https://github.com/loco-rs/loco/pull/1177)
- Custom response header for redirect. [https://github.com/loco-rs/loco/pull/1186](https://github.com/loco-rs/loco/pull/1186)
- Added run_on_start feature to scheduler. [https://github.com/loco-rs/loco/pull/1184](https://github.com/loco-rs/loco/pull/1184)
- feat: public jwt extractor from non-mutable reference to parts. [https://github.com/loco-rs/loco/pull/1190](https://github.com/loco-rs/loco/pull/1190)

## v0.14

- feat: smart migration generator. you can now generate migration based on naming them for creating a table, adding columns, references, join tables and more. [https://github.com/loco-rs/loco/pull/1086](https://github.com/loco-rs/loco/pull/1086)
- feat: `cargo loco routes` will now pretty-print routes
- fix: guard jwt error behind feature flag. [https://github.com/loco-rs/loco/pull/1032](https://github.com/loco-rs/loco/pull/1032)
- fix: logger file_appender not using the seperated format setting. [https://github.com/loco-rs/loco/pull/1036](https://github.com/loco-rs/loco/pull/1036)
- seed cli command. [https://github.com/loco-rs/loco/pull/1046](https://github.com/loco-rs/loco/pull/1046)
- Updated validator to 0.19. [https://github.com/loco-rs/loco/pull/993](https://github.com/loco-rs/loco/pull/993)
  ### Breaking Changes
  Bump validator to 0.19 in your local `Cargo.toml`
- Testing helpers: simplified function calls + adding html selector. [https://github.com/loco-rs/loco/pull/1047](https://github.com/loco-rs/loco/pull/1047)

  ### Breaking Changes

  #### Updated Import Paths

  The testing module import path has been updated. To adapt your code, update imports from:

  ```rust
  use loco_rs::testing;
  ```

  to:

  ```rust
  use testing::prelude::*;
  ```

  #### Simplified Function Calls

  Function calls within the testing module no longer require the testing:: prefix. Update your code accordingly. For example:

  Before:

  ```rust
  let boot = testing::boot_test::<App>().await.unwrap();
  ```

  After:

  ```rust
  let boot = boot_test::<App>().await.unwrap();
  ```

- implement commands to manage background jobs. [https://github.com/loco-rs/loco/pull/1071](https://github.com/loco-rs/loco/pull/1071)
- magic link. [https://github.com/loco-rs/loco/pull/1085](https://github.com/loco-rs/loco/pull/1085)
- infer migration. [https://github.com/loco-rs/loco/pull/1086](https://github.com/loco-rs/loco/pull/1086)
- Remove unnecessary calls to 'register_tasks' functions in scheduler. [https://github.com/loco-rs/loco/pull/1100](https://github.com/loco-rs/loco/pull/1100)
- implement commands to manage background jobs. [https://github.com/loco-rs/loco/pull/1071](https://github.com/loco-rs/loco/pull/1071)
- expose hello_name for SMTP client config. [https://github.com/loco-rs/loco/pull/1057](https://github.com/loco-rs/loco/pull/1057)
- use reqwest with rustls rather than openssl. [https://github.com/loco-rs/loco/pull/1058](https://github.com/loco-rs/loco/pull/1058)
- more flexible config, take more values from ENV. [https://github.com/loco-rs/loco/pull/1058](https://github.com/loco-rs/loco/pull/1058)
- refactor: Use opendal to replace object_store. [https://github.com/loco-rs/loco/pull/897](https://github.com/loco-rs/loco/pull/897)
- allow override loco template. [https://github.com/loco-rs/loco/pull/1102](https://github.com/loco-rs/loco/pull/1102)
- support custom config folder. [https://github.com/loco-rs/loco/pull/1081](https://github.com/loco-rs/loco/pull/1081)
- feat: upgrade to Axum 8. [https://github.com/loco-rs/loco/pull/1130](https://github.com/loco-rs/loco/pull/1130)
- create load config hook. [https://github.com/loco-rs/loco/pull/1143](https://github.com/loco-rs/loco/pull/1143)
- initial impl new migration dsl. [https://github.com/loco-rs/loco/pull/1125](https://github.com/loco-rs/loco/pull/1125)
- allow disable limit_payload middleware. [https://github.com/loco-rs/loco/pull/1113](https://github.com/loco-rs/loco/pull/1113)

## v0.13.2

- static fallback now returns 200 and not 404 [https://github.com/loco-rs/loco/pull/991](https://github.com/loco-rs/loco/pull/991)
- cache system now has expiry [https://github.com/loco-rs/loco/pull/1006](https://github.com/loco-rs/loco/pull/1006)
- fixed: http interface binding [https://github.com/loco-rs/loco/pull/1007](https://github.com/loco-rs/loco/pull/1007)
- JWT claims now editable and public [https://github.com/loco-rs/loco/issues/988](https://github.com/loco-rs/loco/issues/988)
- CORS now not enabled in dev mode to avoid friction [https://github.com/loco-rs/loco/pull/1009](https://github.com/loco-rs/loco/pull/1009)
- fixed: task code generation now injects in all cases [https://github.com/loco-rs/loco/pull/1012](https://github.com/loco-rs/loco/pull/1012)

**BREAKING**
In your `app.rs` add the following injection comment at the bottom:

```rust
fn register_tasks(tasks: &mut Tasks) {
    tasks.register(tasks::user_report::UserReport);
    tasks.register(tasks::seed::SeedData);
    tasks.register(tasks::foo::Foo);
    // tasks-inject (do not remove)
}
```

- fix: seeding now sets autoincrement fields in the relevant DBs [https://github.com/loco-rs/loco/pull/1014](https://github.com/loco-rs/loco/pull/1014)
- fix: avoid generating entities from queue tables when the queue backend is database based [https://github.com/loco-rs/loco/issues/1013](https://github.com/loco-rs/loco/issues/1013)
- removed: channels moved to an initializer [https://github.com/loco-rs/loco/issues/892](https://github.com/loco-rs/loco/issues/892)
  **BREAKING**
  See how this looks like in [https://github.com/loco-rs/chat-rooms](https://github.com/loco-rs/chat-rooms)

## v0.13.0

- Added SQLite background job support [https://github.com/loco-rs/loco/pull/969](https://github.com/loco-rs/loco/pull/969)
- Added automatic updating of `updated_at` on change [https://github.com/loco-rs/loco/pull/962](https://github.com/loco-rs/loco/pull/962)
- fixed codegen injection point in migrations [https://github.com/loco-rs/loco/pull/952](https://github.com/loco-rs/loco/pull/952)

**NOTE: update your migration listing module like so:**

```rust
// migrations/src/lib.rs
  vec![
      Box::new(m20220101_000001_users::Migration),
      Box::new(m20231103_114510_notes::Migration),
      Box::new(m20240416_071825_roles::Migration),
      Box::new(m20240416_082115_users_roles::Migration),
      // inject-above (do not remove this comment)
  ]
```

Add the comment just before the closing array (`inject-above`)

- Added ability to name references in [https://github.com/loco-rs/loco/pull/955](https://github.com/loco-rs/loco/pull/955):

```sh
$ generate scaffold posts title:string! content:string! written_by:references:users approved_by:references:users
```

- Added hot-reload like experience to Tera templates [https://github.com/loco-rs/loco/issues/977](https://github.com/loco-rs/loco/issues/977), in debug builds only.

**NOTE: update your initializers `after_routes` like so:**

```rust
// src/initializers/view_engine.rs
async fn after_routes(&self, router: AxumRouter, _ctx: &AppContext) -> Result<AxumRouter> {
    #[allow(unused_mut)]
    let mut tera_engine = engines::TeraView::build()?;
    if std::path::Path::new(I18N_DIR).exists() {
        let arc = ArcLoader::builder(&I18N_DIR, unic_langid::langid!("en-US"))
            .shared_resources(Some(&[I18N_SHARED.into()]))
            .customize(|bundle| bundle.set_use_isolating(false))
            .build()
            .map_err(|e| Error::string(&e.to_string()))?;
        #[cfg(debug_assertions)]
        tera_engine
            .tera
            .lock()
            .expect("lock")
            .register_function("t", FluentLoader::new(arc));

        #[cfg(not(debug_assertions))]
        tera_engine
            .tera
            .register_function("t", FluentLoader::new(arc));
        info!("locales loaded");
    }

    Ok(router.layer(Extension(ViewEngine::from(tera_engine))))
}
```

- `loco doctor` now checks for app-specific minimum dependency versions. This should help in upgrades. `doctor` also supports "production only" checks which you can run in production with `loco doctor --production`. This, for example, will check your connections but will not check dependencies. [https://github.com/loco-rs/loco/pull/931](https://github.com/loco-rs/loco/pull/931)
- Use a single loco-rs dep for a whole project. [https://github.com/loco-rs/loco/pull/927](https://github.com/loco-rs/loco/pull/927)
- chore: fix generated testcase. [https://github.com/loco-rs/loco/pull/939](https://github.com/loco-rs/loco/pull/939)
- chore: Correct cargo test message. [https://github.com/loco-rs/loco/pull/938](https://github.com/loco-rs/loco/pull/938)
- Add relevant meta tags for better defaults. [https://github.com/loco-rs/loco/pull/943](https://github.com/loco-rs/loco/pull/943)
- Update cli message with correct command. [https://github.com/loco-rs/loco/pull/942](https://github.com/loco-rs/loco/pull/942)
- remove lazy_static. [https://github.com/loco-rs/loco/pull/941](https://github.com/loco-rs/loco/pull/941)
- change update HTTP verb semantics to put+patch. [https://github.com/loco-rs/loco/pull/919](https://github.com/loco-rs/loco/pull/919)
- Fixed HTML scaffold error. [https://github.com/loco-rs/loco/pull/960](https://github.com/loco-rs/loco/pull/960)
- Scaffolded HTML update method should be POST. [https://github.com/loco-rs/loco/pull/963](https://github.com/loco-rs/loco/pull/963)

## v0.12.0

This release have been primarily about cleanups and simplification.

Please update:

- `loco-rs`
- `loco-cli`

Changes:

- **generators (BREAKING)**: all prefixes in starters (e.g. `/api`) are now _local to each controller_, and generators will be prefix-aware (`--api` generator will add an `/api` prefix to controllers) [https://github.com/loco-rs/loco/pull/818](https://github.com/loco-rs/loco/pull/818)

To migrate, please move prefixes from `app.rs` to each controller you use in `controllers/`, for example in `notes` controller:

```rust
Routes::new()
    .prefix("api/notes")
    .add("/", get(list))
```

- **starters**: removed `.devcontainer` which can now be found in [loco-devcontainer](https://github.com/loco-rs/loco-devcontainer)
- **starters**: removed example `notes` scaffold (model, controllers, etc), and unified `user` and `auth` into a single file: `auth.rs`
- **generators**: `scaffold` generator will now generate a CRUD with `PUT` and `PATCH` semantics for updating an entity [https://github.com/loco-rs/loco/issues/896](https://github.com/loco-rs/loco/issues/896)
- **cleanup**: `loco-extras` was moved out of the repo, but we've incorporated `MultiDB` and `ExtraDB` from `extras` into `loco-rs` [https://github.com/loco-rs/loco/pull/917](https://github.com/loco-rs/loco/pull/917)

- `cargo loco doctor` now checks for minimal required SeaORM CLI version
- **BREAKING** Improved migration generator. If you have an existing migration project, add the following comment indicator to the top of the `vec` statement and right below the opening bracked like so in `migration/src/lib.rs`:

```rust
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            // inject-below (do not remove this comment)
```

## v0.11.0

- Upgrade **SeaORM to v1.1.0**
- Added OpenAPI example
- Improve health route [https://github.com/loco-rs/loco/pull/851](https://github.com/loco-rs/loco/pull/851)
- Add good pragmas to Sqlite [https://github.com/loco-rs/loco/pull/848](https://github.com/loco-rs/loco/pull/848)
- Upgrade to rsbuild 1.0. [https://github.com/loco-rs/loco/pull/792](https://github.com/loco-rs/loco/pull/792)
- Implements fmt::Debug to pub structs. [https://github.com/loco-rs/loco/pull/812](https://github.com/loco-rs/loco/pull/812)
- Add num_workers config for sidekiq queue. [https://github.com/loco-rs/loco/pull/823](https://github.com/loco-rs/loco/pull/823)
- Fix some comments in the starters and example code. [https://github.com/loco-rs/loco/pull/824](https://github.com/loco-rs/loco/pull/824)
- Fix Y2038 bug for JWT on 32 bit platforms. [https://github.com/loco-rs/loco/pull/825](https://github.com/loco-rs/loco/pull/825)
- Make App URL in Boot Banner Clickable. [https://github.com/loco-rs/loco/pull/826](https://github.com/loco-rs/loco/pull/826)
- Add `--no-banner` flag to allow disabling the banner display. [https://github.com/loco-rs/loco/pull/839](https://github.com/loco-rs/loco/pull/839)
- add on_shutdown hook. [https://github.com/loco-rs/loco/pull/842](https://github.com/loco-rs/loco/pull/842)

## v0.10.1

- `Format(respond_to): Format` extractor in controller can now be replaced with `respond_to: RespondTo` extractor for less typing.
- When supplying data to views, you can now use `data!` instead of `serde_json::json!` for shorthand.
- Refactor middlewares. [https://github.com/loco-rs/loco/pull/785](https://github.com/loco-rs/loco/pull/785). Middleware selection, configuration, and tweaking is MUCH more powerful and convenient now. You can keep the `middleware:` section empty or remove it now, see more in [the middleware docs](https://loco.rs/docs/the-app/controller/#middleware)
- **NEW (BREAKING)** background worker subsystem is now queue agnostic. Providing for both Redis and Postgres with a change of configuration. This means you can now use a full-Postgres stack to remove Redis as a dependency if you wish. Here are steps to migrate your codebase:

```rust
// in your app.rs, change the worker registration code:

// BEFORE
fn connect_workers<'a>(p: &'a mut Processor, ctx: &'a AppContext) {
    p.register(DownloadWorker::build(ctx));
}

// AFTER
async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()>{
    queue.register(DownloadWorker::build(ctx)).await?;
    Ok(())
}

// in your app.rs, replace the `worker` module references.
// REMOVE
worker::{AppWorker, Processor},
// REPLACE WITH
bgworker::{BackgroundWorker, Queue},

// in your workers change the signature, and add the `build` function

// BEFORE
impl worker::Worker<DownloadWorkerArgs> for DownloadWorker {
    async fn perform(&self, args: DownloadWorkerArgs) -> worker::Result<()> {

// AFTER
#[async_trait]
impl BackgroundWorker<DownloadWorkerArgs> for DownloadWorker {
    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }
    async fn perform(&self, args: DownloadWorkerArgs) -> Result<()> {

// Finally, remove the `AppWorker` trait implementation completely.

// REMOVE
impl worker::AppWorker<DownloadWorkerArgs> for DownloadWorker {
    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }
}
```

Finally, update your `development.yaml` and `test.yaml` with a `kind`:

```yaml
queue:
  kind: Redis # add this to the existing `queue` section
```

- **UPGRADED (BREAKING)**: `validator` crate was upgraded which require some small tweaks to work with the new API:

```rust
// BEFORE:
#[validate(custom = "validation::is_valid_email")]
pub email: String,

// AFTER:
#[validate(custom (function = "validation::is_valid_email"))]
pub email: String,
```

Then update your `Cargo.toml` to take version `0.18`:

```toml
# update
validator = { version = "0.18" }
```

- **UPGRADED (BREAKING)**: `axum-test` crate was upgraded
  Update your `Cargo.toml` to version `16`:

```toml
# update
axum-test = { version = "16" }
```

## v0.9.0

- Add fallback behavior. [https://github.com/loco-rs/loco/pull/732](https://github.com/loco-rs/loco/pull/732)
- Add Scheduler Feature for Running Cron Jobs. [https://github.com/loco-rs/loco/pull/735](https://github.com/loco-rs/loco/pull/735)
- Add `--html`, `--htmx` and `--api` flags to scaffold CLI command. [https://github.com/loco-rs/loco/pull/749](https://github.com/loco-rs/loco/pull/749)
- Add base template for scaffold generation. [https://github.com/loco-rs/loco/pull/752](https://github.com/loco-rs/loco/pull/752)
- Connect Redis only when the worker is BackgroundQueue. [https://github.com/loco-rs/loco/pull/755](https://github.com/loco-rs/loco/pull/755)
- Add loco doctor --config. [https://github.com/loco-rs/loco/pull/736](https://github.com/loco-rs/loco/pull/736)
- Rename demo: blo -> demo_app. [https://github.com/loco-rs/loco/pull/741](https://github.com/loco-rs/loco/pull/741)

## v0.8.1

- fix: introduce secondary binary for compile-and-run on Windows. [https://github.com/loco-rs/loco/pull/727](https://github.com/loco-rs/loco/pull/727)

## v0.8.0

- Added: loco-cli (`loco new`) now receives options from CLI and/or interactively asks for configuration options such as which asset pipeline, background worker type, or database provider to use.
- Fix: custom queue names now merge with default queues.
- Added `remote_ip` middleware for resolving client remote IP when under a proxy or loadbalancer, similar to the Rails `remote_ip` middleware.
- Added `secure_headers` middleware for setting secure headers by default, similar to how [https://github.com/github/secure_headers](https://github.com/github/secure_headers) works. This is now ON by default to promote security-by-default.
- Added: `money`, `blob` types to entitie generator.

## 0.7.0

- Moving to _timezone aware timestamps_. From now on migrations will generate **timestamps with time zone** by default. Moving to TZ aware timestamps in combination with newly revamped timestamp code generation in SeaORM v1.0.0 finally allows for _seamlessly_ moving between using `sqlite` and `postgres` with minimal or no entities code changes (resolved [this long standing issue](https://github.com/loco-rs/loco/issues/518#issuecomment-2051708319)). TZ aware timestamps also aligns us with how Rails works today (initially Rails had a no-tz timestamps, and today the default is to use timestamps). If not specified the TZ is the server TZ, which is usually UTC, therefore semantically this is almost like a no-tz timestamp.

**A few highlights:**

Generated entities will now always use `DateTimeWithTimeZone` for the default timestamp fields:

```
...
Generating users.rs
    > Column `created_at`: DateTimeWithTimeZone, not_null
    > Column `updated_at`: DateTimeWithTimeZone, not_null
...
```

For better cross database provider compatibility, from now on prefer the `tstz` type instead of just `ts` when using generators (i.e. `cargo loco generate model movie released:tstz`)

- remove eyer lib. [https://github.com/loco-rs/loco/pull/650](https://github.com/loco-rs/loco/pull/650)

  ### Breaking Changes:

  1.  Update the Main Function in src/bin/main

      Replace the return type of the main function:

      **Before:**

      ```rust
      async fn main() -> eyre::Result<()>
      ```

      **After:**

      ```rust
      async fn main() -> loco_rs::Result<()>
      ```

  2.  Modify examples/playground.rs
      You need to apply two changes here:

          a. Update the Function Signature
          **Before:**

          ```rust
          async fn main() -> eyre::Result<()>
          ```

          **After:**

          ```rust
          async fn main() -> loco_rs::Result<()>
          ```

          b. Adjust the Context Handling
          **Before:**

          ```rust
          let _ctx = playground::<App>().await.context("playground")?;
          ```

          **After:**

          ```rust
          let _ctx = playground::<App>().await?;
          ```

      Note,
      If you are using eyre in your project, you can continue to do so. We have only removed this crate from our base code dependencies.

- Bump rstest crate to 0.21.0. [https://github.com/loco-rs/loco/pull/650](https://github.com/loco-rs/loco/pull/650)
- Bump serial_test crate to 3.1.1. [https://github.com/loco-rs/loco/pull/651](https://github.com/loco-rs/loco/pull/651)
- Bumo object store to create to 0.10.2. [https://github.com/loco-rs/loco/pull/654](https://github.com/loco-rs/loco/pull/654)
- Bump axum crate to 0.7.5. [https://github.com/loco-rs/loco/pull/652](https://github.com/loco-rs/loco/pull/652)
- Add Hooks::before_routes to give user control over initial axum::Router construction. [https://github.com/loco-rs/loco/pull/646](https://github.com/loco-rs/loco/pull/646)
- Support logger file appender. [https://github.com/loco-rs/loco/pull/636](https://github.com/loco-rs/loco/pull/636)
- Response from the template. [https://github.com/loco-rs/loco/pull/682](https://github.com/loco-rs/loco/pull/682)
- Add get_or_insert function to cache layer. [https://github.com/loco-rs/loco/pull/637](https://github.com/loco-rs/loco/pull/637)
- Bump ORM create to 1.0.0. [https://github.com/loco-rs/loco/pull/684](https://github.com/loco-rs/loco/pull/684)

## 0.6.2

- Use Rust-based tooling for SaaS starter frontend. [https://github.com/loco-rs/loco/pull/625](https://github.com/loco-rs/loco/pull/625)
- Default binding to localhost to avoid firewall dialogues during development on macOS. [https://github.com/loco-rs/loco/pull/627](https://github.com/loco-rs/loco/pull/627)
- upgrade sea-orm to 1.0.0 RC 7. [https://github.com/loco-rs/loco/pull/627](https://github.com/loco-rs/loco/pull/639)
- Add a down migration command. [https://github.com/loco-rs/loco/pull/414](https://github.com/loco-rs/loco/pull/414)
- replace create_postgres_database function table_name to db_name. [https://github.com/loco-rs/loco/pull/647](https://github.com/loco-rs/loco/pull/647)

## 0.6.1

- Upgrade htmx generator to htmx2. [https://github.com/loco-rs/loco/pull/629](https://github.com/loco-rs/loco/pull/629)

## 0.6.0 https://github.com/loco-rs/loco/pull/610

- Bump socketioxide to v0.13.1. [https://github.com/loco-rs/loco/pull/594](https://github.com/loco-rs/loco/pull/594)
- Add CC and BCC fields to the mailers. [https://github.com/loco-rs/loco/pull/599](https://github.com/loco-rs/loco/pull/599)
- Delete reset tokens after use. [https://github.com/loco-rs/loco/pull/602](https://github.com/loco-rs/loco/pull/602)
- Generator html support delete entity. [https://github.com/loco-rs/loco/pull/604](https://github.com/loco-rs/loco/pull/604)
- **Breaking changes** move task args from BTreeMap to struct. [https://github.com/loco-rs/loco/pull/609](https://github.com/loco-rs/loco/pull/609)
  - Change task signature from `async fn run(&self, app_context: &AppContext, vars: &BTreeMap<String, String>)` to `async fn run(&self, _app_context: &AppContext, _vars: &task::Vars) -> Result<()>`
  - **Breaking changes** change default port to 5150. [https://github.com/loco-rs/loco/pull/611](https://github.com/loco-rs/loco/pull/611)
- Update shuttle version in deployment generation. [https://github.com/loco-rs/loco/pull/616](https://github.com/loco-rs/loco/pull/616)

## v0.5.0 https://github.com/loco-rs/loco/pull/593

- refactor auth middleware for supporting bearer, cookie and query. [https://github.com/loco-rs/loco/pull/560](https://github.com/loco-rs/loco/pull/560)
- SeaORM upgraded: `rc1` -> `rc4`. [https://github.com/loco-rs/loco/pull/585](https://github.com/loco-rs/loco/pull/585)
- Adding Cache to app content. [https://github.com/loco-rs/loco/pull/570](https://github.com/loco-rs/loco/pull/570)
- Apply a layer to a specific handler using `layer` method. [https://github.com/loco-rs/loco/pull/554](https://github.com/loco-rs/loco/pull/554)
- Add the debug macro to the templates to improve the errors. [https://github.com/loco-rs/loco/pull/547](https://github.com/loco-rs/loco/pull/547)
- Opentelemetry initializer. [https://github.com/loco-rs/loco/pull/531](https://github.com/loco-rs/loco/pull/531)
- Refactor auth middleware for supporting bearer, cookie and query [https://github.com/loco-rs/loco/pull/560](https://github.com/loco-rs/loco/pull/560)
- Add redirect response [https://github.com/loco-rs/loco/pull/563](https://github.com/loco-rs/loco/pull/563)
- **Breaking changes** Adding a custom claims `Option<serde_json::Value>` to the `UserClaims` struct (type changed). [https://github.com/loco-rs/loco/pull/578](https://github.com/loco-rs/loco/pull/578)
- **Breaking changes** Refactored DSL and Pagination: namespace changes. [https://github.com/loco-rs/loco/pull/566](https://github.com/loco-rs/loco/pull/566)
  - Replaced `model::query::dsl::` with `model::query`.
  - Replaced `model::query::exec::paginate` with `model::query::paginate`.
  - Updated the `PaginatedResponse` struct. Refer to its usage example [here](https://github.com/loco-rs/loco/blob/master/examples/demo/src/views/notes.rs#L29).
- **Breaking changes** When introducing the Cache system which is much more flexible than having just Redis, we now call the 'redis' member simply a 'queue' which indicates it should be used only for the internal queue and not as a general purpose cache. In the application configuration setting `redis`, change to `queue`. [https://github.com/loco-rs/loco/pull/590](https://github.com/loco-rs/loco/pull/590)

```yaml
# before:
redis:
# after:
queue:
```

- **Breaking changes** We have made a few parts of the context pluggable, such as the `storage` and new `cache` subsystems, this is why we decided to let you configure the context entirely before starting up your app. As a result, if you have a storage building hook code it should move to `after_context`, see example [here](https://github.com/loco-rs/loco/pull/570/files#diff-5534e8826fb82e5c7f2587d270a51b48009341e79889d1504e6b63b2f0b652bdR83). [https://github.com/loco-rs/loco/pull/570](https://github.com/loco-rs/loco/pull/570)

## v0.4.0

- Refactored model validation for better developer experience. Added a few traits and structs to `loco::prelude` for a smoother import story. Introducing `Validatable`:

```rust
impl Validatable for super::_entities::users::ActiveModel {
    fn validator(&self) -> Box<dyn Validate> {
        Box::new(Validator {
            name: self.name.as_ref().to_owned(),
            email: self.email.as_ref().to_owned(),
        })
    }
}

// now you can call `user.validate()` freely
```

- Refactored type field mapping to be centralized. Now model, scaffold share the same field mapping, so no more gaps like [https://github.com/loco-rs/loco/issues/513](https://github.com/loco-rs/loco/issues/513) (e.g. when calling `loco generate model title:string` the ability to map `string` into something useful in the code generation side)
  **NOTE** the `_integer` class of types are now just `_int`, e.g. `big_int`, so that it correlate with the `int` field name in a better way

- Adding to to quiery dsl `is_in` and `is_not_in`. [https://github.com/loco-rs/loco/pull/507](https://github.com/loco-rs/loco/pull/507)
- Added: in your configuration you can now use an `initializers:` section for initializer specific settings

  ```yaml
  # Initializers Configuration
  initializers:
  # oauth2:
  #   authorization_code: # Authorization code grant type
  #     - client_identifier: google # Identifier for the OAuth2 provider. Replace 'google' with your provider's name if different, must be unique within the oauth2 config.
  #       ... other fields
  ```

- Docs: fix schema data types mapping. [https://github.com/loco-rs/loco/pull/506](https://github.com/loco-rs/loco/pull/506)
- Let Result accept other errors. [https://github.com/loco-rs/loco/pull/505](https://github.com/loco-rs/loco/pull/505)
- Allow trailing slashes in URIs by adding the NormalizePathLayer. [https://github.com/loco-rs/loco/pull/481](https://github.com/loco-rs/loco/pull/481)
- **BREAKING** Move from `Result<impl IntoResponse>` to `Result<Response>`. This enables much greater flexibility building APIs, where with `Result<Response>` you mix and match response types based on custom logic (returning JSON and HTML/String in the same route).
- **Added**: mime responders similar to `respond_to` in Rails:

1. Use the `Format` extractor
2. Match on `respond_to`
3. Create different content for different response formats

The following route will always return JSON, unless explicitly asked for HTML with a
`Content-Type: text/html` (or `Accept: `) header:

```rust
pub async fn get_one(
    Format(respond_to): Format,
    Path(id): Path<i32>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    let item = load_item(&ctx, id).await?;
    match respond_to {
        RespondTo::Html => format::html(&format!("<html><body>{:?}</body></html>", item.title)),
        _ => format::json(item),
    }
}
```

## 0.3.2

- Redisgin pagination. [https://github.com/loco-rs/loco/pull/463](https://github.com/loco-rs/loco/pull/463)
- Wrap seaorm query and condition for common use cases. [https://github.com/loco-rs/loco/pull/463](https://github.com/loco-rs/loco/pull/463)
- Adding to loco-extras initializer for extra or multiple db. [https://github.com/loco-rs/loco/pull/471](https://github.com/loco-rs/loco/pull/471)
- Scaffold now supporting different templates such as API,HTML or htmx, this future is in beta.[https://github.com/loco-rs/loco/pull/474](https://github.com/loco-rs/loco/pull/474)
- Fix generatore fields types + adding tests. [https://github.com/loco-rs/loco/pull/459](https://github.com/loco-rs/loco/pull/459)
- Fix channel cors. [https://github.com/loco-rs/loco/pull/430](https://github.com/loco-rs/loco/pull/430)
- Improve auth controller compatibility with frontend [https://github.com/loco-rs/loco/pull/472](https://github.com/loco-rs/loco/pull/472)

## 0.3.1

- **Breaking changes** Upgrade sea-orm to v1.0.0-rc.1. [https://github.com/loco-rs/loco/pull/420](https://github.com/loco-rs/loco/pull/420)
  Needs to update `sea-orm` crate to use `v1.0.0-rc.1` version.
- Implemented file upload support with versatile strategies. [https://github.com/loco-rs/loco/pull/423](https://github.com/loco-rs/loco/pull/423)
- Create a `loco_extra` crate to share common basic implementations. [https://github.com/loco-rs/loco/pull/425](https://github.com/loco-rs/loco/pull/425)
- Update shuttle deployment template to 0.38. [https://github.com/loco-rs/loco/pull/422](https://github.com/loco-rs/loco/pull/422)
- Enhancement: Move the Serve to Hook flow with the ability to override default serve settings. [https://github.com/loco-rs/loco/pull/418](https://github.com/loco-rs/loco/pull/418)
- Avoid cloning sea_query::ColumnDef. [https://github.com/loco-rs/loco/pull/415](https://github.com/loco-rs/loco/pull/415)
- Allow required UUID type in a scaffold. [https://github.com/loco-rs/loco/pull/408](https://github.com/loco-rs/loco/pull/408)
- Cover `SqlxMySqlPoolConnection` in db.rs. [https://github.com/loco-rs/loco/pull/411](https://github.com/loco-rs/loco/pull/411)
- Update worker docs and change default worker mode. [https://github.com/loco-rs/loco/pull/412](https://github.com/loco-rs/loco/pull/412)
- Added server-side view generation through a new `ViewEngine` infrastructure and `Tera` server-side templates: [https://github.com/loco-rs/loco/pull/389](https://github.com/loco-rs/loco/pull/389)
- Added `generate model --migration-only` [https://github.com/loco-rs/loco/issues/400](https://github.com/loco-rs/loco/issues/400)
- Add JSON to scaffold gen. [https://github.com/loco-rs/loco/pull/396](https://github.com/loco-rs/loco/pull/396)
- Add --binding(-b) and --port(-b) to `cargo loco start`.[https://github.com/loco-rs/loco/pull/402](https://github.com/loco-rs/loco/pull/402)

## 0.2.3

- Add: support for [pre-compressed assets](https://github.com/loco-rs/loco/pull/370/files).
- Added: Support socket channels, see working example [here](https://github.com/loco-rs/chat-rooms). [https://github.com/loco-rs/loco/pull/380](https://github.com/loco-rs/loco/pull/380)
- refactor: optimize checking permissions on Postgres. [9416c](https://github.com/loco-rs/loco/commit/9416c5db85a27e3d30471374effec3fe88bf80a2)
- Added: E2E db. [https://github.com/loco-rs/loco/pull/371](https://github.com/loco-rs/loco/pull/371)

## v0.2.2

- fix: public fields in mailer-op. [e51b7e](https://github.com/loco-rs/loco/commit/e51b7e64e7667c519451ac8a8bea574b2c5d4403)
- fix: handle missing db permissions. [e51b7e](https://github.com/loco-rs/loco/commit/e51b7e64e7667c519451ac8a8bea574b2c5d4403)

## v0.2.1

- enable compression for CompressionLayer, not etag. [https://github.com/loco-rs/loco/pull/356](https://github.com/loco-rs/loco/pull/356)
- Fix nullable JSONB column schema definition. [https://github.com/loco-rs/loco/pull/357](https://github.com/loco-rs/loco/pull/357)

## v0.2.0

- Add: Loco now has Initializers ([see the docs](https://loco.rs/docs/the-app/initializers/)). Initializers help you integrate infra into your app in a seamless way, as well as share pieces of setup code between your projects
- Add: an `init_logger` hook in `src/app.rs` for those who want to take ownership of their logging and tracing stack.
- Add: Return a JSON schema when payload json could not serialize to a struct. [https://github.com/loco-rs/loco/pull/343](https://github.com/loco-rs/loco/pull/343)
- Init logger in cli.rs. [https://github.com/loco-rs/loco/pull/338](https://github.com/loco-rs/loco/pull/338)
- Add: return JSON schema in panic HTTP layer. [https://github.com/loco-rs/loco/pull/336](https://github.com/loco-rs/loco/pull/336)
- Add: JSON field support in model generation. [https://github.com/loco-rs/loco/pull/327](https://github.com/loco-rs/loco/pull/327) [https://github.com/loco-rs/loco/pull/332](https://github.com/loco-rs/loco/pull/332)
- Add: float support in model generation. [https://github.com/loco-rs/loco/pull/317](https://github.com/loco-rs/loco/pull/317)
- Fix: conflicting idx definition on M:M migration. [https://github.com/loco-rs/loco/issues/311](https://github.com/loco-rs/loco/issues/311)
- Add: **Breaking changes** Supply `AppContext` to `routes` Hook. Migration steps in `src/app.rs`:

```rust
// src/app.rs: add app context to routes function
impl Hooks for App {
  ...
  fn routes(_ctx: &AppContext) -> AppRoutes;
  ...
}
```

- Add: **Breaking changes** change parameter type from `&str` to `&Environment` in `src/app.rs`

```rust
// src/app.rs: change parameter type for `environment` from `&str` to `&Environment`
impl Hooks for App {
    ...
    async fn boot(mode: StartMode, environment: &Environment) -> Result<BootResult> {
        create_app::<Self>(mode, environment).await
    }
    ...
```

- Added: setting cookies:

```rust
format::render()
    .cookies(&[
        cookie::Cookie::new("foo", "bar"),
        cookie::Cookie::new("baz", "qux"),
    ])?
    .etag("foobar")?
    .json(notes)
```

## v0.1.9

- Adding [pagination](https://loco.rs/docs/the-app/pagination/) on Models. [https://github.com/loco-rs/loco/pull/238](https://github.com/loco-rs/loco/pull/238)
- Adding compression middleware. [https://github.com/loco-rs/loco/pull/205](https://github.com/loco-rs/loco/pull/205)
  Added support for [compression middleware](https://docs.rs/tower-http/0.5.0/tower_http/compression/index.html).
  usage:

```yaml
middlewares:
  compression:
    enable: true
```

- Create a new Database from the CLI. [https://github.com/loco-rs/loco/pull/223](https://github.com/loco-rs/loco/pull/223)
- Validate if seaorm CLI is installed before running `cargo loco db entities` and show a better error to the user. [https://github.com/loco-rs/loco/pull/212](https://github.com/loco-rs/loco/pull/212)
- Adding to `saas and `rest-api` starters a redis and DB in GitHub action workflow to allow users work with github action out of the box. [https://github.com/loco-rs/loco/pull/215](https://github.com/loco-rs/loco/pull/215)
- Adding the app name and the environment to the DB name when creating a new starter. [https://github.com/loco-rs/loco/pull/216](https://github.com/loco-rs/loco/pull/216)
- Fix generator when users adding a `created_at` or `update_at` fields. [https://github.com/loco-rs/loco/pull/214](https://github.com/loco-rs/loco/pull/214)
- Add: `format::render` which allows a builder-like formatting, including setting etag and ad-hoc headers
- Add: Etag middleware, enabled by default in starter projects. Once you set an Etag it will check for cache headers and return `304` if needed. To enable etag in your existing project:

```yaml
#...
middlewares:
  etag:
    enable: true
```

usage:

```rust
  format::render()
      .etag("foobar")?
      .json(Entity::find().all(&ctx.db).await?)
```

#### Authentication: Added API Token Authentication!

- See [https://github.com/loco-rs/loco/pull/217](https://github.com/loco-rs/loco/pull/217)
  Now when you generate a `saas starter` or `rest api` starter you will get additional authentication methods for free:

- Added: authentication added -- **api authentication** where each user has an API token in the schema, and you can authenticate with `Bearer` against that user.
- Added: authentication added -- `JWTWithUser` extractor, which is a convenience for resolving the authenticated JWT claims into a current user from database

**migrating an existing codebase**

Add the following to your generated `src/models/user.rs`:

```rust
#[async_trait]
impl Authenticable for super::_entities::users::Model {
    async fn find_by_api_key(db: &DatabaseConnection, api_key: &str) -> ModelResult<Self> {
        let user = users::Entity::find()
            .filter(users::Column::ApiKey.eq(api_key))
            .one(db)
            .await?;
        user.ok_or_else(|| ModelError::EntityNotFound)
    }

    async fn find_by_claims_key(db: &DatabaseConnection, claims_key: &str) -> ModelResult<Self> {
        super::_entities::users::Model::find_by_pid(db, claims_key).await
    }
}
```

Update imports in this file to include `model::Authenticable`:

```rust
use loco_rs::{
    auth, hash,
    model::{Authenticable, ModelError, ModelResult},
    validation,
    validator::Validate,
};
```

## v0.1.8

- Added: `loco version` for getting an operable version string containing logical crate version and git SHA if available: `0.3.0 (<git sha>)`

To migrate to this behavior from earlier versions, it requires adding the following to your `app.rs` app hooks:

```rust
    fn app_version() -> String {
        format!(
            "{} ({})",
            env!("CARGO_PKG_VERSION"),
            option_env!("BUILD_SHA")
                .or(option_env!("GITHUB_SHA"))
                .unwrap_or("dev")
        )
    }
```

Reminder: `loco --version` will give you the current Loco framework which your app was built against and `loco version` gives you your app version.

- Added: `loco generate migration` for adding ad-hoc migrations
- Added: added support in model generator for many-to-many link table generation via `loco generate model --link`
- Docs: added Migration section, added relations documentation 1:M, M:M
- Adding .devcontainer to starter projects [https://github.com/loco-rs/loco/issues/170](https://github.com/loco-rs/loco/issues/170)
- **Braking changes**: Adding `Hooks::boot` application. Migration steps:
  ```rust
  // Load boot::{create_app, BootResult, StartMode} from loco_rs lib
  // Load migration: use migration::Migrator; Only when using DB
  // Adding boot hook with the following code
  impl Hooks for App {
    ...
    async fn boot(mode: StartMode, environment: &str) -> Result<BootResult> {
      // With DB:
      create_app::<Self, Migrator>(mode, environment).await
      // Without DB:
      create_app::<Self>(mode, environment).await
    }
    ...
  }
  ```

## v0.1.7

- Added pretty backtraces [https://github.com/loco-rs/loco/issues/41](https://github.com/loco-rs/loco/issues/41)
- adding tests for note requests [https://github.com/loco-rs/loco/pull/156](https://github.com/loco-rs/loco/pull/156)
- Define the min rust version the loco can run [https://github.com/loco-rs/loco/pull/164](https://github.com/loco-rs/loco/pull/164)
- Added `cargo loco doctor` cli command for validate and diagnose configurations. [https://github.com/loco-rs/loco/pull/145](https://github.com/loco-rs/loco/pull/145)
- Added ability to specify `settings:` in config files, which are available in context
- Adding compilation mode in the banner. [https://github.com/loco-rs/loco/pull/127](https://github.com/loco-rs/loco/pull/127)
- Support shuttle deployment generator. [https://github.com/loco-rs/loco/pull/124](https://github.com/loco-rs/loco/pull/124)
- Adding a static asset middleware which allows to serve static folder/data. Enable this section in config. [https://github.com/loco-rs/loco/pull/134](https://github.com/loco-rs/loco/pull/134)
  ```yaml
  static:
    enable: true
    # ensure that both the folder.path and fallback file path are existence.
    must_exist: true
    folder:
      uri: "/assets"
      path: "frontend/dist"
    fallback: "frontend/dist/index.html"
  ```
- fix: `loco generate request` test template. [https://github.com/loco-rs/loco/pull/133](https://github.com/loco-rs/loco/pull/133)
- Improve docker deployment generator. [https://github.com/loco-rs/loco/pull/131](https://github.com/loco-rs/loco/pull/131)

## v0.1.6

- refactor: local settings are now `<env>.local.yaml` and available for all environments, for example you can add a local `test.local.yaml` and `development.local.yaml`
- refactor: removed `config-rs` and now doing config loading by ourselves.
- fix: email template rendering will not escape URLs
- Config with variables: It is now possible to use [tera](https://keats.github.io/tera) templates in config YAML files

Example of pulling a port from environment:

```yaml
server:
  port: { { get_env(name="NODE_PORT", default=5150) } }
```

It is possible to use any `tera` templating constructs such as loops, conditionals, etc. inside YAML configuration files.

- Mailer: expose `stub` in non-test

- `Hooks::before_run` with a default blank implementation. You can now code some custom loading of resources or other things before the app runs
- an LLM inference example, text generation in Rust, using an API (`examples/inference`)
- Loco starters version & create release script [https://github.com/loco-rs/loco/pull/110](https://github.com/loco-rs/loco/pull/110)
- Configure Cors middleware [https://github.com/loco-rs/loco/pull/114](https://github.com/loco-rs/loco/pull/114)
- `Hooks::after_routes` Invoke this function after the Loco routers have been constructed. This function enables you to configure custom Axum logics, such as layers, that are compatible with Axum. [https://github.com/loco-rs/loco/pull/114](https://github.com/loco-rs/loco/pull/114)
- Adding docker deployment generator [https://github.com/loco-rs/loco/pull/119](https://github.com/loco-rs/loco/pull/119)

DOCS:

- Remove duplicated docs in auth section
- FAQ docs: [https://github.com/loco-rs/loco/pull/116](https://github.com/loco-rs/loco/pull/116)

ENHANCEMENTS:

- Remove unused libs: [https://github.com/loco-rs/loco/pull/106](https://github.com/loco-rs/loco/pull/106)
- turn off default features in tokio [https://github.com/loco-rs/loco/pull/118](https://github.com/loco-rs/loco/pull/118)

## 0.1.5

NEW FEATURES

- `format:html` [https://github.com/loco-rs/loco/issues/74](https://github.com/loco-rs/loco/issues/74)
- Create a stateless HTML starter [https://github.com/loco-rs/loco/pull/100](https://github.com/loco-rs/loco/pull/100)
- Added worker generator + adding a way to test workers [https://github.com/loco-rs/loco/pull/92](https://github.com/loco-rs/loco/pull/92)

ENHANCEMENTS:

- CI: allows cargo cli run on fork prs [https://github.com/loco-rs/loco/pull/96](https://github.com/loco-rs/loco/pull/96)
