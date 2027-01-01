---
title: Validate and hook into model writes
description: Put field rules on a model with #[validate], read the errors, and normalise or halt writes with the Callbacks trait.
sidebar:
  order: 4
---

**Goal:** keep bad data out of the database from the model itself — field rules that run on every `create` and `update`, and callbacks that normalise a value or stop a write — so every caller (handler, task, worker, test) gets the same behaviour.

This is validation of *stored* data. Validation of an incoming request body is a different layer: see [Validate requests](/docs/how-to/validate-requests). Examples assume the `Post` and `Tag` models from [Add a model](/docs/how-to/add-model) and [Relate models](/docs/how-to/model-associations).

## 1. Put rules on the fields

Add `#[validate(..)]` attributes to the struct fields. The rules run before any statement of `create`, `update`, `insert_all` and `upsert_all`:

```rust
#[model(crate = loco_rs::orm, timestamps)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    #[validate(presence)]
    #[validate(length(maximum = 120))]
    pub title: String,
    pub content: Option<String>,
}

#[model(crate = loco_rs::orm, timestamps)]
pub struct Tag {
    pub id: Id<Tag>,
    #[validate(presence, uniqueness)]
    #[validate(length(maximum = 30))]
    pub name: String,
}
```

The generator writes `#[validate(presence)]` for a required text column (`name:string!`) and `uniqueness` for a unique one (`name:string^`). The usual rules are:

| Rule | Meaning |
|---|---|
| `presence` | not `NULL`, and not blank for a `String` |
| `length(minimum = .., maximum = ..)` | counts characters, not bytes |
| `uniqueness`, `uniqueness(scope = other_column)` | checked with a `SELECT` before the write |
| `range(min = .., max = ..)` | inclusive bounds for a number |
| `format(with = "^[a-z]+$")`, `email`, `url` | a regex or a built-in format |
| `inclusion = [..]`, `exclusion = [..]`, `inclusion([..], message = "..")` | allowed or reserved values; a `NULL` fails `inclusion` and `format` unless the rule says `allow_nil` |

Add `on = create` or `on = update` to run a rule for one operation only, and `message = ".."` to change its text. A rule with options takes it inside its parentheses: `length(minimum = 2, message = "..")`, `email(message = "..")`. The texts are Rails' English ones and are not looked up in `assets/i18n`; for another language, write `message` or translate in the handler. The complete table, custom rules and rules that compare two columns are in `loco-orm/docs/guide/basics.md` §18 and `callbacks-and-validations.md`.

<div class="infobox">
<code>uniqueness</code> is a <code>SELECT</code>, so two simultaneous writes can both pass it. Keep a unique index on the column too (<code>name:string^</code> in the generator does) and treat <code>orm::Error::UniqueViolation</code> as the race losing.
</div>

## 2. Read the errors

A failed rule is an `orm::Error::Validation`, and the row is not written:

```rust
let result = Post::new()
    .set(Post::user_id, user.id)
    .set(Post::title, "")
    .create()
    .await;

match result {
    Err(orm::Error::Validation(errors)) => {
        let messages: Vec<String> = errors.on(Post::title).map(ToString::to_string).collect();
        assert_eq!(messages, ["can't be blank"]);
    }
    other => panic!("expected a validation error, got {other:?}"),
}
```

Errors are keyed by the typed column constant — `errors.on(Post::title)` — never by a string. In a handler you rarely match on them: `?` converts the error to a `loco_rs::Error` and the response is **422 Unprocessable Entity** (`UniqueViolation` and `Stale` answer 409, a missing record 404). Your own checks add to the same list with `errors.add(Post::title, "is too long")`.

A model method can refuse in the same way, without a failed rule. The caller gets the same 422, with the message under the name you give:

```rust
impl Post {
    pub async fn publish(&self) -> orm::Result<Self> {
        if self.title.is_empty() {
            let mut errors = orm::error::ValidationErrors::new();
            errors.add(Post::title, "can't be blank when published");
            // for a rule that is not about one column
            errors.add_base("base", "is not ready");
            return Err(orm::Error::Validation(errors));
        }
        self.change().set(Post::published, true).update().await
    }
}
```

## 3. Normalise or halt with callbacks

Turn callbacks on with `callbacks` in the `#[model(..)]` attribute and implement the `Callbacks` trait. Every method has an empty default, so write only the ones you need:

```rust
#[model(crate = loco_rs::orm, timestamps, callbacks)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

impl Callbacks for Tag {
    // Normalise, or halt the write with `Err`.
    fn before_create(new: &mut Draft<'_, Self>) -> orm::Result<()> {
        let Some(name) = new.get(Tag::name) else {
            return Ok(());
        };
        if name.trim().eq_ignore_ascii_case("admin") {
            return Err(orm::Error::aborted::<Self>(Op::Create));
        }
        new.set(Tag::name, name.trim().to_lowercase());
        Ok(())
    }

    // Runs once the transaction that wrote the row has committed.
    fn after_commit(&self, op: Op) {
        if matches!(op, Op::Create) {
            tracing::info!(tag = %self.name, "tag created");
        }
    }
}
```

```rust
let tag = Tag::new().set(Tag::name, "  Rust ").create().await?;
assert_eq!(tag.name, "rust");

let err = Tag::new().set(Tag::name, "Admin").create().await.unwrap_err();
assert!(matches!(err, orm::Error::Aborted { .. })); // 422 from a handler
```

The hooks and when they run:

| Hook | Runs | Can it stop the write? |
|---|---|---|
| `before_create`, `before_update`, `before_destroy` | before the statement; synchronous | yes: return `Err` (`orm::Error::aborted::<Self>(op)` is the typed "halted" error) |
| `validate_in` | async, after the `#[validate]` rules, with the database: for a rule that needs a query | yes: add to `errors` |
| `after_write` | async, after the statement, inside the same transaction | yes: an error rolls the transaction back |
| `after_commit` | after the outermost transaction commits | no |
| `after_commit_in` | async, at the same point; for jobs, mail and queries | no: the row stays, and the caller gets the error |
| `after_rollback` | when the write was undone: an error, a panic, a request cut off, or the nested `tx.transaction(..)` block around it rolled back | no |

Put checks that must hold for *every* row in `#[validate]`, and side effects and normalisation in callbacks. Send mail or enqueue jobs from `after_commit_in`, not `after_write`, so a rolled-back write does not announce itself. Bulk operations (`insert_all`, `update_all`, `delete_all`, `upsert_all`) skip callbacks, and `touch` runs only `after_commit`, `after_commit_in` and `after_rollback`; see `loco-orm/docs/guide/basics.md` §7 and `callbacks-and-validations.md` for callback chains.

### Queue a job from a callback

A callback gets no `ctx`. `AppContext::current()` is the app of the request, job or task that runs it:

```rust
pub struct NewCommentJob;

impl Job for NewCommentJob {
    type Args = Comment;

    async fn perform(_ctx: &AppContext, comment: Comment) -> Result<()> {
        tracing::info!(comment = %comment.id, "new comment");
        Ok(())
    }
}

#[model(crate = loco_rs::orm, callbacks)]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
}

impl Callbacks for Comment {
    // after the commit, so a rolled-back comment tells nobody
    async fn after_commit_in(&self, op: Op, _db: &Db) -> orm::Result<()> {
        if matches!(op, Op::Create) {
            let ctx = AppContext::current().map_err(orm::Error::other)?;
            NewCommentJob::perform_later(&ctx, self)
                .await
                .map_err(orm::Error::other)?;
        }
        Ok(())
    }
}
```

It also works in `app.scope(..)` of a test and in what `loco_rs::spawn` starts. Anywhere else it is an error, not a panic. In a handler, job or task, pass the `ctx` you have.

## Verify

```sh
$ cargo test
```

**Result:** a blank title or a duplicate tag is rejected with a typed error and a 422/409 response, and the same model code normalises tag names wherever a tag is created.

## Next

- [Relate models](/docs/how-to/model-associations) to connect the validated models.
- [Transactions and locking](/docs/how-to/transactions-locking) — callbacks join the transaction the write runs in.
