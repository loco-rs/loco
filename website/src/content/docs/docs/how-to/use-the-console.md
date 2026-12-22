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

List the models the console can name in `src/app.rs`. `cargo loco generate model` adds a line at the marker:

```rust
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
| `Post::create(#{title: "Hello"})`, `post.update(#{title: "Bye"})` | writes, with validations and callbacks |
| `sql("SELECT 1 AS one")` | rows as maps, or the number of rows a write changed |
| `app.get(path)`, `app.post(path, #{title: "x"})` | a request to the app in this process: `.status`, `.headers`, `.body`, `.json()`. Cookies are kept between requests |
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

What you type is kept in `tmp/console_history`. New apps ignore `tmp/` in `.gitignore`; add it to yours: the file holds whatever you typed.

## 3. Choose what it may change

| Command | Writes |
|---|---|
| `cargo loco console` | are saved. In production the console is read-only instead |
| `cargo loco console --sandbox` | go into one transaction, rolled back when you leave |
| `cargo loco console --read-only` | are refused by the database |
| `cargo loco console --write` | are saved, in production too |

Requests made with `app` follow the same rule. Jobs sent to Redis, email and files are outside the transaction: a sandbox does not undo them.

## 4. Evaluate one expression

```sh
cargo loco eval 'Post::count()' --json
```

```json
{"ok":true,"value":3,"sql":["SELECT COUNT(*) FROM \"posts\""],"ms":1.2}
```

`eval` is read-only in every environment unless you add `--write`. A failure prints `{"ok":false,"error":{..}}` and exits with a status other than 0.

## 5. Run a Rust script

When you need real Rust, put it in a file. `ctx`, `db` and `args` are in scope, and so is `?`:

```rust
use my_app::models::posts::Post;

let count = Post::count().await?;
println!("{count} posts, arguments {args:?}");
```

```sh
cargo loco runner scripts/report.rs --since 2024
```

The file is compiled as an example of your app, so it can use everything the app and its dev-dependencies export. Writes are saved.

## 6. Describe the app

```sh
cargo loco describe --json
```

prints the models with their columns, associations and scopes, and the routes, jobs and tasks. It needs no extra feature.

`cargo loco skills` writes the same into `.claude/skills/loco/app.md` and `.agents/skills/loco/app.md`, with every command in `cli.md`, for coding agents to read. Run `cargo loco skills --check` in CI to fail when they are out of date.
