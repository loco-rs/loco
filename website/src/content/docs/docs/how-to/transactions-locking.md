---
title: Use transactions and locks
description: Group writes in a transaction, nest savepoints, lock rows for update, and detect concurrent edits with optimistic locking.
sidebar:
  order: 5
---

**Goal:** make several writes succeed or fail together, and stop two requests from overwriting each other's changes.

Loco never opens a transaction implicitly around a handler. A single `create` or `update` is atomic on its own; anything that spans two writes opts in. Examples assume the `Post` and `Comment` models from [Relate models](/docs/how-to/model-associations), and run in a handler, task or job, where statements find the app's database on their own ([how that works](/docs/explanation/finding-the-database)).

## 1. Commit or roll back a group of writes

`transaction(..)` (in the prelude) opens a transaction on the app's database and scopes itself: every statement inside the block runs in it, with no executor to pass. `Ok` commits; `Err`, a panic or a cancelled request rolls back:

```rust
async fn publish_with_first_comment(user_id: Id<User>) -> Result<Post> {
    transaction(async |_tx| {
        let post = Post::new()
            .set(Post::user_id, user_id)
            .set(Post::title, "Launch")
            .create()
            .await?;
        Comment::new()
            .set(Comment::post_id, post.id)
            .set(Comment::body, "First!")
            .create()
            .await?;
        Ok(post)
    })
    .await
}
```

If the comment fails a validation, the `?` returns early and the post is rolled back with it — nothing is stored.

`after_rollback` callbacks run in every one of these cases, also when the client disconnected or the timeout middleware cut the request off. Once the `COMMIT` has been sent, a client that disconnects no longer matters: the `after_commit` callbacks run to their end. A callback that fails when the request is already gone is reported to `ctx.errors`, and a server that shuts down waits for callbacks in progress. If the connection to the database is lost while it answers the `COMMIT`, nobody knows whether the transaction was applied, and neither callback runs, as in Rails.

<div class="infobox">
The closure's error type must be convertible from <code>orm::Error</code>. Inside a function that returns <code>loco_rs::Result</code> it is inferred; elsewhere say it with a typed binding or <code>Ok::&lt;_, orm::Error&gt;(..)</code>. <code>transaction_with</code> (section 3) needs <code>orm::Result</code> because the error must also be able to report a database failure; a handler converts it back with <code>?</code>.
</div>

Callbacks and counter caches run inside the transaction, and `after_commit` hooks fire only when the outermost transaction commits. A helper that is handed a database (`db: &Db`) runs its statements with `.on(db)`; if `db` is the one the transaction is open on, the statement joins the transaction instead of taking a second connection.

Jobs and `deliver_later` mails queued inside the block follow the transaction: they start after the commit, and a rollback drops them. See [Add a background job](/docs/how-to/add-worker#inside-a-transaction).

## 2. Roll back part of a transaction (savepoints)

Three calls look like "a transaction inside a transaction", and they behave differently:

- **`transaction(..)` inside a transaction joins it.** There is no savepoint: an error in the inner block is returned to you, but the writes it already made stay in the outer transaction and commit with it. This is what lets a model method open its own transaction and still be called from a bigger one.
- **`tx.transaction(..)` on the transaction handle opens a savepoint.** If the inner block fails, only the savepoint is rolled back and the outer transaction carries on. The handle comes from `ctx.db.transaction(async |tx| ..)`.
- **Don't call `db.transaction(..)` inside a transaction.** It starts a separate transaction on a second connection, which commits on its own even if the outer one later rolls back (on SQLite it can wait on the outer transaction's write lock and time out). Use `tx.transaction(..)` or the free `transaction(..)` instead.

<div class="infobox">
A test has one connection, so there a <code>db.transaction(..)</code> inside a transaction is a savepoint and rolls back together with the outer one. Outside tests it commits on its own. The mistake can therefore pass its tests and only show up in production.
</div>

```rust
async fn comment_with_fallback(db: &Db, post_id: Id<Post>, body: &str) -> Result<()> {
    db.transaction(async |tx| {
        let attempt: orm::Result<Comment> = tx
            .transaction(async |_savepoint| {
                Comment::new()
                    .set(Comment::post_id, post_id)
                    .set(Comment::body, body)
                    .create()
                    .await
            })
            .await;
        if attempt.is_err() {
            // Only the savepoint was rolled back: the transaction goes on.
            Comment::new()
                .set(Comment::post_id, post_id)
                .set(Comment::body, "(empty)")
                .create()
                .await?;
        }
        Ok(())
    })
    .await
}
```

To roll back to a point and keep going, name the savepoint and run the statements on it with `.on(..)`:

```rust
db.transaction(async |tx| {
    let first = tx.savepoint("first").await?;
    Comment::new()
        .set(Comment::post_id, post_id)
        .set(Comment::body, "undone")
        .create()
        .on(&first)
        .await?;
    first.rollback_to().await?; // the comment is gone, the savepoint is still open
    Comment::new()
        .set(Comment::post_id, post_id)
        .set(Comment::body, "stays")
        .create()
        .on(&first)
        .await?;
    first.release().await?; // the second one stays, in the transaction
    Ok::<_, orm::Error>(())
})
.await?;
```

For a transaction that spans something a closure cannot (a stream, a test that always rolls back) take a guard instead: `db.begin().await?` returns a `Transaction` with `commit()` and `rollback()`; dropping it rolls back. A guard is not the scope, so run statements on it with `.on(&tx)`, or run a block of code in it with `tx.scope(async { .. }).await`. A statement that names no database while the guard is open fails at once, because it would run on another connection and survive the rollback; write `.on(&ctx.db)` where you mean that. More in `loco-orm/docs/guide/basics.md` §10.

## 3. Lock rows while you change them (pessimistic)

Read-then-write on a row another request may change needs a lock. `lock()` turns the query into `SELECT .. FOR UPDATE`; the row stays locked until the transaction ends:

```rust
async fn rename_locked(id: Id<Post>) -> Result<()> {
    transaction(async |_tx| {
        let post = Post::filter(Post::id.eq(id)).lock().one().await?;
        post.change()
            .set(Post::title, format!("{} (edited)", post.title))
            .update()
            .await?;
        Ok(())
    })
    .await
}
```

For a job-queue style claim — take one row nobody else holds — add `skip_locked()`:

```rust
async fn claim_next_draft() -> Result<Option<Post>> {
    transaction(async |_tx| {
        Ok(Post::filter(Post::status.eq(PostStatus::Draft))
            .order(Post::id)
            .limit(1)
            .lock()
            .skip_locked()
            .first()
            .await?)
    })
    .await
}
```

`nowait()`, `for_share()` and `for_key_share()` are the other variants. A lock only works on the primary connection: it will not compile against a read replica.

**SQLite has no row locks.** The clause is left out of the SQL there, so the same code runs on SQLite and PostgreSQL, but SQLite serialises writers by locking the whole database. Start the transaction with `TxOptions::new().immediate()` to take that write lock up front instead of failing halfway through a read-then-write:

```rust
async fn touch_up(db: &Db, id: Id<Post>) -> orm::Result<()> {
    db.transaction_with(TxOptions::new().immediate(), async |_tx| {
        let post = Post::find(id).await?;
        post.change()
            .set(Post::content, Some("Edited".to_string()))
            .update()
            .await?;
        Ok(())
    })
    .await
}
```

Two transactions that lock the same rows in opposite order deadlock on PostgreSQL, and it aborts one of them. Ask for a retry with `TxOptions::retry`; the block may then run more than once, so keep side effects outside it:

```rust
use std::time::Duration;
use loco_rs::orm::{Retry, TxOptions};

async fn swap_titles(db: &Db, a: Id<Post>, b: Id<Post>) -> orm::Result<()> {
    let retry = Retry::times(3).backoff(Duration::from_millis(5), Duration::from_millis(20));
    db.transaction_with(TxOptions::new().retry(retry), async |_tx| {
        let first = Post::filter(Post::id.eq(a)).lock().one().await?;
        let second = Post::filter(Post::id.eq(b)).lock().one().await?;
        let title = first.title.clone();
        first.change().set(Post::title, second.title.clone()).update().await?;
        second.change().set(Post::title, title).update().await?;
        Ok(())
    })
    .await
}
```

Nothing is retried unless you ask. A deadlock (`orm::Error::Deadlock`) or serialization failure (`orm::Error::SerializationFailure`) that reaches a handler's `?` answers **500 Internal Server Error**, as an unrescued `ActiveRecord::Deadlocked` does in Rails.

## 4. Detect concurrent edits (optimistic)

Locks block; optimistic locking instead notices a lost update. Add a counter column to the table and mark it `#[lock_version]` in the model:

```rust no-syntax-check="a struct field to paste, not a whole item"
#[lock_version]
pub lock_version: i64,
```

The migration must give the column a default, because the generator writes `lock_version:int!` as `NOT NULL` with none: add `.default(0)` by hand.

```rust
s.add_column("posts", "lock_version", |c| {
    c.bigint().default(0);
});
```

Every update and delete now checks the version it loaded and bumps it. The second of two stale writers fails with `orm::Error::Stale`:

```rust
let first = Post::find(id).await?;
let second = Post::find(id).await?;

first.change().set(Post::title, "Mine").update().await?;
let lost = second.change().set(Post::title, "Theirs").update().await;
assert!(matches!(lost, Err(orm::Error::Stale { .. })));
```

From a handler `?` turns `Stale` into a **409 Conflict**; send the client the fresh record and let them retry. Use pessimistic locks for short critical sections you control, optimistic locking for edit forms where users hold a record for minutes.

## 5. Know what happens when the visitor leaves

When a visitor closes the page or their connection drops, the server stops running the handler, at the `.await` it has reached. For the database this means:

- **A query that is running** is cancelled on PostgreSQL. It does not go on using the server, and the next request does not wait for it. On SQLite a statement that has started runs to its end.
- **A transaction that is open** is rolled back. None of its writes stay.
- **A single write outside a transaction** may or may not have been applied, depending on how far it got.
- **Everything after that `.await`** does not run.

So put writes that belong together in one transaction, and give work that must finish even if nobody is waiting, such as a payment or an email, to a [background job](/docs/how-to/add-worker).

## Verify

```sh
$ cargo test
```

**Result:** related writes commit or roll back together, queue-style claims never hand the same row to two workers, and a stale edit fails loudly instead of silently overwriting.

## Next

- [Validations and callbacks](/docs/how-to/model-validations-callbacks) that run inside these transactions.
- `loco-orm/docs/guide/basics.md` §10 and `querying.md` §12 for isolation levels, retries and every lock variant.
