---
title: How a query finds its database
description: Queries and writes take no database argument. Where the connection comes from — a request, a job, a task, a transaction, or an explicit .on(&db) — and what happens when there is none.
sidebar:
  order: 8
---

A query or a write in a Loco app names no database. A handler reads a post like this:

```rust
async fn show(Path(id): Path<Id<Post>>) -> Result<Response> {
    let post = Post::find(id).await?;
    format::json(PostView::new(&post))
}
```

`Post::find(id)` builds the statement; awaiting it runs the statement on a database that loco-orm finds for you. This page explains where that database comes from, how to pick another one, and the one place it can go missing.

## 1. Where the database comes from

When a statement is awaited, loco-orm takes the first of these that applies:

1. **`.on(&e)`**: a database (or transaction) you name on the statement itself, `Post::find(id).on(&replica)`.
2. **The enclosing scope.** Loco opens one around everything it runs for you:
   - every request, for the whole handler and its middleware;
   - every background job, in every worker mode (`BackgroundAsync`, `BackgroundQueue`, `ForegroundBlocking`);
   - every `cargo loco task` run (the scheduler runs tasks this way too);
   - every `cargo loco db` command: migrations, seeds, truncate and dump;
   - the boot hooks: `after_context`, initializers, `on_shutdown`;
   - a request test run through `request(..)`;
   - a task started with [`loco_rs::spawn`](#4-tasks-you-spawn-yourself);
   - a transaction block (see [§3](#3-transactions));
   - your own `ctx.db.scope(async { .. })`.

   In each of them the scope is the app's database, `ctx.db`.
3. Otherwise, **an error**: see [§6](#6-when-no-database-is-found). There is no process-wide default database, not even when only one pool is open: code outside every scope names its database.

So in app code you usually write nothing at all:

```rust
// a handler, a worker's `perform`, a task's `run`: all scoped
let post = Post::new()
    .set(Post::title, "Hello")
    .set(Post::views, 0)
    .create()
    .await?;
let found = Post::find_by(Post::title.eq("Hello")).await?;
let recent = Post::query().order(Post::id.desc()).limit(10).all().await?;
let total = Post::count().await?;
```

## 2. Naming a database: `.on(&db)`

`.on(..)` goes on the statement, after the builder and before the `.await`. It wins over any scope:

```rust
async fn count_everywhere(archive_db: Db) -> Result<i64> {
    let main_posts = Post::count().await?;                  // the app's database
    let archived = Post::count().on(&archive_db).await?;    // another one
    Ok(main_posts + archived)
}
```

Use it for a second database (a replica, a legacy database, one from [`MultiDb`](/docs/how-to/multi-database)), and in code that holds a handle and wants to be explicit about it. A function that receives a database runs its statements with `.on(db)`:

```rust
pub async fn popular_posts(db: &Db) -> orm::Result<i64> {
    Post::filter(Post::views.gt(100)).count().on(db).await
}
```

## 3. Transactions

`transaction(..)` (in the prelude) opens a transaction on the database in scope. It scopes itself: every statement inside that names no database runs in the transaction. `Ok` commits, `Err` rolls back:

```rust
let post = transaction(async |_tx| {
    let post = Post::new()
        .set(Post::title, "Hello")
        .set(Post::views, 0)
        .create()
        .await?;
    Post::filter(Post::id.eq(post.id))
        .change()
        .set(Post::views, Post::views + 1)
        .update_all()
        .await?;
    Ok::<_, orm::Error>(post)
})
.await?;
```

For a database that is not the app's, call it on the handle: `reports.transaction(async |tx| { .. })`. Inside a transaction, `.on(&db)` on that same database joins the transaction rather than taking a second connection, so a helper that takes `db: &Db` and uses `.on(db)` is safe to call from inside one. A `transaction(..)` block inside another one joins the outer transaction, as in Rails; `tx.transaction(..)` on the block's handle is a savepoint.

A guard from `ctx.db.begin()` is not a scope. While one is open, a statement that names no database fails:

```text
a transaction opened with `begin()` is open here, and this statement does not name it: it would run on another connection, outside the transaction. Add `.on(&tx)`, or use `db.transaction(..)`, whose block runs its statements in the transaction. To run it outside on purpose, name the database: `.on(&db)`
```

In Rails such a statement joins the transaction, because the thread owns the connection. Here several futures can share a scope (`tokio::join!`), and joining could put one future's write in another's transaction, so Loco asks which one you mean. The check ends with the guard, and other requests, jobs and `loco_rs::spawn`ed tasks are not affected. It works within one scope: open the guard outside every scope, or in another one, and on PostgreSQL a statement in `app.scope(..)` runs beside it and is committed by itself.

## 4. Tasks you spawn yourself

`tokio::spawn` starts the task outside the caller's scope, so its statements fail with "no database in scope". Use `loco_rs::spawn` instead. It takes the same future and carries the caller's database and [clock](/docs/how-to/request-tests#6-move-the-clock-instead-of-sleeping) into the task:

```rust
loco_rs::spawn(async move {
    let bumped = Post::filter(Post::id.eq(id))
        .change()
        .set(Post::views, Post::views + 1)
        .update_all()
        .await;
    if let Err(err) = bumped {
        tracing::warn!(%err, "could not count the view");
    }
});
```

A statement that fails this way is never silent: when its error is dropped with the task, it is logged with the place of the statement and sent to [`ctx.errors`](/docs/how-to/see-what-a-request-did). A new app also has a `clippy.toml` that makes clippy point at `tokio::spawn`.

`loco_rs::spawn` returns tokio's `JoinHandle`, so you can also await the task's result.

Inside a transaction it carries the pool, not the transaction: the spawned task may outlive the transaction. `cargo loco doctor` flags a bare `tokio::spawn` whose future reaches the ORM; see [Run doctor](/docs/how-to/run-doctor). For jobs that should survive a restart, use a [background job](/docs/how-to/add-worker) instead.

In a test the task uses the test's connection, so it sees the test's rows and is rolled back with them. See [what the test's transaction covers](/docs/how-to/model-tests#5-what-the-tests-transaction-covers).

## 5. Tests

A request a test sends runs in the request scope as usual, and so does a job or task the test runs. A test that calls model code directly wraps the call in `app.scope(..)`:

```rust
#[tokio::test]
async fn counts_posts() -> Result<()> {
    let app = boot_test::<App>().await?;

    app.scope(async {
        Post::new()
            .set(Post::title, "Hello")
            .set(Post::views, 0)
            .create()
            .await?;
        assert_eq!(Post::count().await?, 1);
        Ok(())
    })
    .await
}
```

A test that boots two apps, or opens a second database next to the app's, says which database each statement uses the same way:

```rust
let a = first.ctx.db.clone();
let b = second.ctx.db.clone();
assert_eq!(Post::count().on(&a).await?, 1);
b.scope(async {
    assert_eq!(Post::count().await?, 0);    // in `b`
    Ok::<_, orm::Error>(())
})
.await?;
```

Tests that run in parallel in one binary and each open their own database are in the same position: give each statement its `.on(&db)`, or wrap the test body in `db.scope(..)`.

## 6. When no database is found

A statement outside every scope, with no `.on(..)`, fails with `orm::Error::Scope`:

```text
no database in scope: run this inside db.scope(..) or name the database with .on(&db). A task started with `tokio::spawn` is outside the scope: start it with Loco's `spawn`
```

In a request that becomes a `500`. The usual causes:

- a `tokio::spawn`ed task: use `loco_rs::spawn` ([§4](#4-tasks-you-spawn-yourself));
- a closure given to `tokio::task::spawn_blocking`, or a thread of your own: name the database with `.on(&db)` there;
- a test body that calls model code after `boot_test()`: wrap it in `app.scope(async { .. })`;
- a standalone binary or example that connects with `Db::connect`: run its work inside `db.scope(..)`, or name the database with `.on(&db)`;
- a library function that runs before the app has booted: take a `&Db` and use `.on(db)`.

An app that comes from SeaORM drops the `db` argument of its queries: see [the upgrade guide](/docs/extras/upgrades#step-5-queries).
