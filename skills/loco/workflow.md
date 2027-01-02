# From a request to running code

The order of operations. `doctrine.md` tells you what good Loco looks like; this
tells you how to produce it without burning turns.

---

## Every change has the same shape

```
generate  →  migrate  →  edit the generated file  →  prove it is wired  →  test
```

Skipping step 1 is the most expensive mistake available to you. Rust has no
autoloading: a file you hand-write is not a module, a handler you hand-write is
not a route, a job you hand-write is never registered. The code compiles and
is never reached, and the symptom — "my endpoint 404s" — sends you looking in
the wrong place for a long time.

The generator writes the file **and every piece of wiring it needs**. For
`cargo loco generate job mailer_retry` that is:

| It writes | Where |
|---|---|
| the job | `src/jobs/mailer_retry_job.rs` |
| the module declaration | `pub mod mailer_retry_job;` appended to `src/jobs/mod.rs` |
| the registration | `jobs.register::<crate::jobs::mailer_retry_job::MailerRetryJob>()` injected into `fn jobs` in `src/app.rs` |
| a test | `tests/jobs/mailer_retry_job.rs` |
| the test's module declaration | appended to `tests/jobs/mod.rs` |

You would have had to know about all five. Every generator does this.

---

## Decomposing an English request

Read the request and name the pieces before touching the CLI. Most requests are
a combination of these, and each maps to exactly one generator:

| The user says | You need | Generator |
|---|---|---|
| "posts have a title and a body" | a model + migration | `generate model` |
| "…and I want the usual CRUD endpoints for them" | model + migration + view + controller (+ React pages if `frontend/`) | `generate scaffold` |
| "add an endpoint that does X" | a controller | `generate controller` |
| "add a column to posts" | a migration | `generate migration` |
| "send them an email when X" | a mailer | `generate mailer` |
| "…and the request shouldn't wait for it" | a background job | `generate job` |
| "every night at 3am, do X" | a **task**, plus a scheduler entry | `generate task`, then `generate scheduler` |
| "I need to backfill / import / run something by hand" | a task | `generate task` |
| "only logged-in users can do this" | nothing — `RequireAuthentication` routes and `CurrentUser<User>` | (see `recipes/auth.md`) |
| "users sign up and sign in" | the sign-in a new db app already has | `generate authentication` |
| "remember this value so we don't recompute it" | nothing — `ctx.cache` | (see `doctrine.md` P1) |
| "make this configurable" | nothing — `config/*.yaml` → `ctx.config` | (never `std::env::var`) |

The rows that say "nothing" matter as much as the others: the correct answer is often
*no new file*, because Loco already ships the capability. Check the P1 table in
`doctrine.md` before you add anything.

**Recurring work is always two pieces.** The scheduler holds no work — its
entries shell out to a task by name. So "every night at 3am" means a `Task` that
does the thing, plus an entry under `scheduler:` in `config/<env>.yaml` that runs it. Writing the
logic inside a scheduler entry is not possible (`shell: true` runs a command, not your code).

---

## The generators

```sh
cargo loco generate model <name> <field:type>...
cargo loco generate scaffold <name> <field:type>... [--no-auth] [--without-tz]
cargo loco generate migration <Name> [field:type]...
cargo loco generate controller <name> [actions]... [--no-auth]
cargo loco generate task <name>                        # `posts publish` is `posts:publish`
cargo loco generate job <name>
cargo loco generate mailer <name> [mails]...
cargo loco generate notifier <name>          # Slack, webhooks, email
cargo loco generate attachments              # file attachments: tables and routes
cargo loco generate authentication
cargo loco generate oauth <provider>
cargo loco generate scheduler
cargo loco generate data <name>
cargo loco generate deployment docker|nginx|lambda
cargo loco destroy <generator> <name> [--force]
```

Name a model in the singular (`post`), as in Rails: the struct is `Post` in
`src/models/post.rs`, the table `posts`, the migration `create_posts`, the test
`tests/models/post.rs`, the fixtures `tests/fixtures/posts.yml`. Controllers and views are plural.

`scaffold` is `model` + migration + a typed view (`src/views/`) + a CRUD
controller in one shot. Use it when the user wants CRUD; use `model` +
`controller` separately when the endpoints are not CRUD-shaped.

There is no kind flag: the generators look at the app. `scaffold` writes a JSON
API, plus React pages when the app has a `frontend/`; Inertia pages in an
Inertia app; and HTML pages with all seven Rails actions in a server-rendered
app. `controller` writes a JSON controller and a request test. In an app with
authentication the routes of both need a signed-in user unless you pass
`--no-auth`; in an app without it `scaffold` stops until you do.

### The column DSL

`name:spec`, repeated. The spec grammar:

| Spec | Meaning |
|---|---|
| `title:string` | **nullable** — bare is nullable |
| `title:string!` | `NOT NULL` |
| `email:string^` | unique **and** `NOT NULL` |
| `user:references` | 64-bit foreign key, **`NOT NULL`** |
| `user:references?` | nullable foreign key |
| `user:references:admin_id` | foreign key with a custom column name |
| `author:references{to_table=users}` | foreign key `author_id` to another table |
| `'attachable:morph{Post,Comment}'` | polymorphic reference, always `NOT NULL` |
| `status:enum:draft,live,archived` | enum, `!`/`^` allowed |
| `price:decimal_len:10:2` | precision and scale |
| `tags:array:string` | array; inner is `string`/`int`/`big_int`/`float`/`double`/`bool`; PostgreSQL only |

**The one inconsistency worth memorising:** bare scalars are nullable, but bare
`references` is `NOT NULL`. `references?` is the nullable one. This is
deliberate and it will catch you.

`^` implies `!` — a unique column is always required, so `string^` is both. The
generator rejects `^` on types with no btree index: `bool`, `tstz`, and `json`
(use `jsonb`).

Rails' spellings are accepted too: no type is a `string` (`generate model
person name`), an index follows the type (`name:string:index`,
`email:string:uniq`), and `integer`, `bigint`, `boolean`, `binary`, `datetime`,
`belongs_to` and `decimal{10,2}` mean `int`, `big_int`, `bool`, `blob`, `tstz`,
`references` and `decimal_len:10:2`. `:uniq` alone leaves the column nullable;
`^` does not.

Scalar type names, complete (besides `enum`, `decimal_len`, `var_binary:N` and `binary_len:N`):

`string` `text` `uuid` `bool` `date` `time` `date_time` `tstz` `json` `jsonb`
`blob` `money` `decimal` `float` `double` `small_int` `small_unsigned`
`unsigned` `big_unsigned` `int` `big_int`

Every model gets an `id` primary key automatically. Do not declare one.

### After `generate model` or `generate migration`

```sh
cargo loco db migrate      # apply it
```

Nothing is regenerated from the database: the `#[model]` struct in
`src/models/<name>.rs` *is* the model. `generate model` writes the struct and
the migration together. `generate migration` writes only the migration (the
name picks the template: `AddXToPosts`, `RemoveXFromPosts`, `CreateJoinTablePostTag post tag`), so
add the matching field to the struct yourself — a migration that adds a column
the struct does not declare is invisible to Rust, and a field with no column
fails at the first query.

---

## Continuing where the generator stopped

The generator gives you a correct, empty-bodied skeleton. Your work goes
**inside the files it created**, never alongside them.

| After | The file to edit | What goes in it |
|---|---|---|
| `generate model post` | `src/models/post.rs` | finders, creation and state transitions on `impl Post`; `#[validate(..)]` on fields; `Callbacks` if needed |
| `generate controller` | `src/controllers/<name>.rs` (`admin/posts` is in a namespace), and a page per action in an app that renders them | handler bodies and pages; more routes go in `src/routes.rs` |
| `generate job` | `src/jobs/<name>_job.rs` | set `type Args` (a model, or `Json<..>` of ids), write `perform` |
| `generate task` | `src/tasks/<name>.rs` | write `run`; read args from the `Vars` it hands you |
| `generate mailer` | `src/mailers/<name>_mailer.rs` + `assets/views/<name>_mailer/` + `tests/mailers/<name>_mailer.rs` | the locals, recipient and subject of each mail, and its html and text templates |
| `generate scaffold` | model **and** controller | logic on the model; leave handlers thin |

Two rules that follow from this:

- **Never create a file the generator would have created.** If you find yourself
  writing `src/jobs/foo_job.rs` by hand, stop and run the generator.
- **Never hand-write a `mod` line, a route registration, or a
  `jobs.register(...)`.** If one is missing, the generator did not run, and
  adding it by hand hides that fact instead of fixing it.

The generator refuses to overwrite an existing file (`skip_exists`). If you
generated something with the wrong name, undo it with the same words:

```sh
cargo loco db rollback                 # only if you ran its migration
cargo loco destroy scaffold post
```

`destroy` refuses while the database has the migration applied. It deletes the
files and takes the wiring out again, from the record `generate` left in `.loco/generated/` (keep that directory in git). A file edited since
stops it before anything is deleted; `--force` deletes those too.

---

## Proving it is wired

```sh
cargo loco routes          # every registered route. Your endpoint IS here or it is not served.
cargo loco task            # without a name: every registered task
cargo loco scheduler --list # every scheduled job (needs a `scheduler:` block in config)
cargo loco doctor          # config and DB reachability
cargo loco doctor --wiring # every job, task and controller file is declared and registered
```

Run `cargo loco routes` after adding any endpoint. It is the difference between
"the handler exists" and "the handler runs", and it costs one second. After hand-writing anything, run
`cargo loco doctor --wiring`: it reports code that exists but is never reached
and prints the line to add.

---

## Before you call it done

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

All three. `clippy -D warnings` is not optional style — a Loco app is expected
to be clean under it, and a warning there is frequently a real defect (an
unawaited future, an ignored `Result`).

Then check your own output against the ranked smell list at the end of
`doctrine.md`. The top three account for most of what goes wrong: a model
serialized straight to a response, `tokio::spawn` instead of a job, and a new
dependency for something in the P1 table.

## Upgrading Loco

Change the version in `Cargo.toml`, read the CHANGELOG, then
`cargo loco app update --pretend` to see which framework-owned files differ from
what `loco new` writes now, and `cargo loco app update` to take them one by one.
`cargo loco doctor` last.
