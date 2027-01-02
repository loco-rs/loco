---
title: Use the console
description: Query your models from a prompt with cargo loco console, evaluate one expression with eval, run a Rust script with runner, and describe the app as JSON.
sidebar:
  order: 24
---

Goal: look at data, try a query or run a one-off script against your app, without writing an endpoint or a task.

## 1. Turn it on

A new app with a database has this already. The commands are behind the `console` cargo feature, so a release build can leave them out. In your app's `Cargo.toml`:

```toml
[features]
default = ["console"]
console = ["loco-rs/console"]
```

`cargo build --release --no-default-features` builds without it. It needs a database driver (`sqlite` or `postgres`).

List the models the console can name in `src/app.rs`. `cargo loco generate model` adds the line for you:

```rust
use loco_rs::describe::Models;

// in `impl Hooks for App`
fn models(models: &mut Models) {
    // models-inject (do not remove)
    models.register::<Post>().register::<Comment>();
}
```

## 2. Open a prompt

```sh
cargo loco console
```

```text
loco(dev)> Post::count()
  Post Count (0.2ms)  SELECT COUNT(*) FROM "posts"
=> 3
loco(dev)> app.get("/api/posts/7").status
=> 200
```

The syntax is [Rhai](https://rhai.rs): close to Rust, but not compiled. There is no `await`: each call waits for the database.

| Write | For |
|---|---|
| `let post = Post::find(1);` | keep a value; `last` is the last one shown |
| `Post::filter(#{title: "Hello"}).order("id desc").limit(5)` | a query; the prompt loads and prints it |
| `Post::pluck("title")`, `Post::query().pluck(["id", "title"])` | the values of a column, or an array per row for several |
| `Post::create(#{title: "Hello"})`, `post.update(#{title: "Bye"})`, `post.destroy()` | writes, with validations and callbacks |
| `post.delete()` | deletes the row without callbacks |
| `sql("SELECT 1 AS one")` | rows as maps, or the number of rows a write changed |
| `app.get(path)`, `app.post(path, #{title: "x"})` | a request to the app in this process: `.status`, `.headers`, `.body`, `.json()`. Cookies are kept between requests. It asks for a host the app answers for, unless you pass `#{host: ".."}` as headers |
| `reload()` | rebuild the app and start again. History is kept, variables are not |
| `exit` | leave |

Columns, associations and `#[scope]` functions work without more setup. To call your own methods, mark them:

```rust
#[console(crate = loco_rs::orm)]
impl Post {
    #[console]
    pub fn word_count(&self) -> i64 {
        self.body.split_whitespace().count() as i64
    }
}
```

Ctrl-C stops the line that is running and cancels its query in the database. The prompt comes back with your variables. At the prompt it clears what you typed; leave with `exit` or Ctrl-D.

A script that never ends is stopped too: one line may run 10,000,000 script operations, and then fails with `Too many operations`. That limits loops written in the console, not the work a query does in the database. For more than that, write a [task](/docs/how-to/write-task) or use `cargo loco runner`.

What you type is kept in `tmp/console_history`. New apps ignore `tmp/` in `.gitignore`; add it to yours: the file holds whatever you typed.

## 3. Choose what it may change

| Command | Writes |
|---|---|
| `cargo loco console` | are saved. In production, and on a [database of production](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production) in any environment, the console is read-only instead |
| `cargo loco console --sandbox` | go into one transaction, rolled back when you leave |
| `cargo loco console --read-only` | are refused by the database |
| `cargo loco console --write` | are saved, in production too. There it needs `LOCO_ACTOR`, and [records what you type](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production) |

### What a read-only session does

- The database refuses writes. On SQLite the connection is opened for reading only, on PostgreSQL the session is one read-only transaction.
- `sql(..)` takes one statement at a time. Statements that end or change the transaction or a setting are refused, and so are functions that act outside the transaction, such as `pg_advisory_lock`, `pg_notify`, `nextval`, `txid_current` or `dblink_exec`. A PostgreSQL function passes when it is declared stable or immutable, or is known to be harmless. The same goes for one that runs without being named: behind a view, an operator, a cast, an aggregate, a domain, the default of an argument or a row security policy. Behind a view that is the policy for the view's owner. A foreign table is refused too, also behind a view or a partition. A function that is given SQL, a table or a type as text, such as `query_to_xml`, `table_to_xml` or `pg_input_is_valid`, is refused, since what it runs cannot be looked up. A sandbox also takes the advisory locks that end with a transaction, such as `pg_advisory_xact_lock`.
- `app` sends only `GET`, `HEAD` and `OPTIONS` requests. Any other gets status 403 without reaching the app.
- A second database that the app opened with [`multi_db`](/docs/how-to/multi-database) or `loco_rs::db::connect` is held in the same way, also in a spawned task and while the app starts.
- So is what the app makes with `create_queue_provider`, `create_cache_provider` (Redis) and `create_storage_provider`, and an SMTP mailer of its own refuses to send. This begins before `Hooks::after_context`: an app that queues a job when it starts gets an error there.
- During a `GET`, mail is kept instead of sent, and a line says how many were not sent: the session then ends with status 3, as after every refusal. Enqueueing a job, writing to `ctx.storage` and writing to `ctx.cache` fail.
- If the transaction ends all the same, for example because the connection is lost, the session stops.

A handler that ran into this usually answers 500. The prompt prints the reason under the result, as `refused: ..`, and `eval` fails with it.

Whatever is refused makes the command exit with status 3, also when your script caught the error or you ran `reload()` since. The same goes for what the app tried while it started, in `Hooks::after_context`, even when it went on after the error: `eval` then does not run your script, and the prompt says what was refused and opens.

`--sandbox` lets you write to the database and undoes it. In production, the rules for `app`, mail, jobs, storage and the cache are those of a read-only session. In other environments they are not: a sandbox there does not undo mail, files or what is written to a cache outside the database.

A transaction that a handler or model opens itself, with `ctx.db.begin()` or `transaction(..)`, becomes a part of the session's transaction. Its commit is undone with the rest. Nothing is committed, so `after_commit` callbacks do not run. `ctx.db.acquire()`, which asks for a connection of its own, is refused, also in a read-only session. Sessions and a cache kept in the database are undone too.

A job started in a sandbox outside production depends on `workers.mode`. `BackgroundAsync` and `ForegroundBlocking` run it at once, inside the sandbox. With `BackgroundQueue` it is held: the call succeeds, the log says so, and no worker runs it.

### What it cannot promise

- **Your own SQL functions.** A function, operator, cast or view of yours that is declared stable but calls something with an effect gets through. PostgreSQL trusts the declaration, and so does Loco. A function behind an index, an operator class or a type's own input and output is not looked at.
- **A superuser role.** A superuser can read and write files on the server and end other sessions. Loco refuses the ways it knows, but the database does not stop such a role.
- **The app's own code.** A handler, a `#[console]` method or `Hooks::after_context` that opens a connection without Loco (`loco_orm::Db::connect`, `sqlx`, a Redis client), calls another service, starts a process or writes a file without `ctx.storage` does so in a read-only session as well. So do sessions kept in Redis.
- **Other servers.** Loco refuses `dblink_exec` and its like, and every read of a foreign table: what it runs on its server cannot be looked up. To read one, use `--write`. A function of yours that reaches another server is one of your own SQL functions, see above.
- **Sequences and locks in a sandbox.** Rows are undone. The numbers they took from a PostgreSQL sequence are not, and the locks they need are held until you leave.

For a guarantee that does not depend on Loco, give the console a database role that can only read:

```sql
CREATE ROLE app_reader LOGIN PASSWORD '..' NOSUPERUSER;
GRANT USAGE ON SCHEMA public TO app_reader;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO app_reader;
```

```sh
DATABASE_URL=postgres://app_reader:..@db/my_app cargo loco console --environment production
```

Use a role that owns no tables, and that may not run the functions you want to keep it from.

## 4. Evaluate one expression

```sh
cargo loco eval 'Post::count()' --json
```

```json
{"ok":true,"value":3,"more":0,"sql":["SELECT COUNT(*) FROM \"posts\""],"ms":1.2}
```

`eval` is read-only in every environment unless you add `--write`.

Of an array or a query, `eval` and the prompt print the first 100 rows; of a query printed as text, the first 10. When rows are left out, `N more rows, use --limit <N> (0 for all)` follows, on stderr for `eval`, and with `--json` the number is in `more`. Pass `--limit 500` to either command for another number. A limit in the query (`.limit(5)`, `LIMIT 5`) also keeps the database from reading the rest.

A failure prints `{"ok":false,"error":{..}}` and exits with status 1, with 2 when the expression does not parse, with 3 when something was refused, or with 4 when the model is not in `Hooks::models`.

## 5. Run a Rust script

When you need real Rust, put it in a file. `ctx`, `db` and `args` are in scope, and so is `?`:

```rust
use myapp::models::post::Post;

let count = Post::count().await?;
println!("{count} posts, arguments {args:?}");
```

```sh
cargo loco runner scripts/report.rs --since 2024
```

The file is compiled as an example of your app, so it can use everything the app and its dev-dependencies export. Writes are saved. In production it needs `--write` and `LOCO_ACTOR`.

## 6. Describe the app

```sh
cargo loco describe --json
```

prints the models with their columns, associations and scopes, and the routes, jobs and tasks. It needs no extra feature.

`cargo loco skills` writes the same into `.claude/skills/loco/app.md` and `.agents/skills/loco/app.md`, with every command in `cli.md`, for coding agents to read. Run `cargo loco skills --check` in CI to fail when they are out of date.
