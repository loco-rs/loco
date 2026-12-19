---
title: Use transactions and locks
description: Group writes in a transaction, nest savepoints, lock rows for update, and detect concurrent edits with optimistic locking.
sidebar:
  order: 5
---

**Goal:** make several writes succeed or fail together, and stop two requests from overwriting each other's changes.

Loco never opens a transaction implicitly around a handler. A single `create` or `update` is atomic on its own; anything that spans two writes opts in with `db.transaction(..)`. Examples assume the `Post` and `Comment` models from [Relate models](/docs/how-to/model-associations).

## 1. Commit or roll back a group of writes

`transaction` hands the closure an executor (`tx`) that you pass where you would pass `&ctx.db`. `Ok` commits; `Err`, a panic or a cancelled request rolls back:

```rust
async fn publish_with_first_comment(db: &Db, user_id: Id<User>) -> Result<Post> {
    db.transaction(async |tx| {
        let post = Post::new()
            .set(Post::user_id, user_id)
            .set(Post::title, "Launch")
            .create(tx)
            .await?;
        Comment::new()
            .set(Comment::post_id, post.id)
            .set(Comment::body, "First!")
            .create(tx)
            .await?;
        Ok(post)
    })
    .await
}
```

If the comment fails a validation, the `?` returns early and the post is rolled back with it — nothing is stored. Call the function with `&ctx.db` from a handler.

<div class="infobox">
The closure's error type must be convertible from <code>orm::Error</code>. Inside a function that returns <code>loco_rs::Result</code> it is inferred; elsewhere say it with a typed binding, <code>let done: orm::Result&lt;()&gt; = db.transaction(..).await;</code>. <code>transaction_with</code> (section 3) needs <code>orm::Result</code> because the error must also be able to report a database failure; a handler converts it back with <code>?</code>.
</div>

Callbacks and counter caches join the transaction they run in, and `after_commit` hooks fire only when the outermost transaction commits.

## 2. Nest a savepoint

Calling `transaction` on `tx` opens a savepoint of the open transaction. If its block fails, only the savepoint is rolled back and the outer transaction carries on:

```rust
async fn comment_with_fallback(db: &Db, post_id: Id<Post>, body: &str) -> Result<()> {
    db.transaction(async |tx| {
        let attempt: orm::Result<Comment> = tx
            .transaction(async |savepoint| {
                Comment::new()
                    .set(Comment::post_id, post_id)
                    .set(Comment::body, body)
                    .create(savepoint)
                    .await
            })
            .await;
        if attempt.is_err() {
            // Only the savepoint was rolled back: the transaction goes on.
            Comment::new()
                .set(Comment::post_id, post_id)
                .set(Comment::body, "(empty)")
                .create(tx)
                .await?;
        }
        Ok(())
    })
    .await
}
```

For a transaction that spans something a closure cannot (a stream, a test that always rolls back) take a guard instead: `db.begin().await?` returns a `Transaction` with `commit()` and `rollback()`; dropping it rolls back. Named savepoints (`tx.savepoint("name")`, `rollback_to`, `release`) are in `loco-orm/docs/guide/basics.md` §10.

## 3. Lock rows while you change them (pessimistic)

Read-then-write on a row another request may change needs a lock. `lock()` turns the query into `SELECT .. FOR UPDATE`; the row stays locked until the transaction ends:

```rust
async fn rename_locked(db: &Db, id: Id<Post>) -> Result<()> {
    db.transaction(async |tx| {
        let post = Post::filter(Post::id.eq(id)).lock().one(tx).await?;
        post.change()
            .set(Post::title, format!("{} (edited)", post.title))
            .update(tx)
            .await?;
        Ok(())
    })
    .await
}
```

For a job queue style claim — take one row nobody else holds — add `skip_locked()`:

```rust
async fn claim_next_draft(db: &Db) -> orm::Result<Option<Post>> {
    db.transaction(async |tx| {
        Post::filter(Post::status.eq(PostStatus::Draft))
            .order(Post::id)
            .limit(1)
            .lock()
            .skip_locked()
            .first(tx)
            .await
    })
    .await
}
```

`nowait()`, `for_share()` and `for_key_share()` are the other variants. A lock only works on the primary connection: it will not compile against a read replica.

**SQLite has no row locks.** The clause is left out of the SQL there, so the same code runs on SQLite and PostgreSQL, but SQLite serialises writers by locking the whole database. Start the transaction with `TxOptions::new().immediate()` to take that write lock up front instead of failing halfway through a read-then-write:

```rust
async fn touch_up(db: &Db, id: Id<Post>) -> orm::Result<()> {
    db.transaction_with(TxOptions::new().immediate(), async |tx| {
        let post = Post::find(id, tx).await?;
        post.change()
            .set(Post::content, Some("Edited".to_string()))
            .update(tx)
            .await?;
        Ok(())
    })
    .await
}
```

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
let first = Post::find(id, &ctx.db).await?;
let second = Post::find(id, &ctx.db).await?;

first.change().set(Post::title, "Mine").update(&ctx.db).await?;
let lost = second.change().set(Post::title, "Theirs").update(&ctx.db).await;
assert!(matches!(lost, Err(orm::Error::Stale { .. })));
```

From a handler `?` turns `Stale` into a **409 Conflict**; send the client the fresh record and let them retry. Use pessimistic locks for short critical sections you control, optimistic locking for edit forms where users hold a record for minutes.

## Verify

```sh
$ cargo test
```

**Result:** related writes commit or roll back together, queue-style claims never hand the same row to two workers, and a stale edit fails loudly instead of silently overwriting.

## Next

- [Validations and callbacks](/docs/how-to/model-validations-callbacks) that run inside these transactions.
- `loco-orm/docs/guide/basics.md` §10 and `querying.md` §12 for isolation levels, retries and every lock variant.
