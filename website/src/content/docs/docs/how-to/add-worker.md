---
title: Add a background job
description: Generate a job, implement Job, queue it with perform_later, and run a worker.
sidebar:
  order: 20
---

Goal: move slow work (sending mail, calling a third-party API, resizing an image) out of the request, as with Rails' Active Job.

## Prerequisites

A queue backend (Redis, Postgres or SQLite) if jobs must survive a restart: see [Choose a queue backend](/docs/how-to/choose-queue-backend). `workers.mode: BackgroundAsync` needs none.

## 1. Generate the job

```sh
cargo loco generate job notify_commenters
```

This creates `src/jobs/notify_commenters_job.rs` with its test under `tests/jobs/`, and registers it in `Hooks::jobs`.

## 2. Write `perform`

A model can be the argument. It is queued as its id and loaded again before `perform` runs, so the job sees the row as it is then:

```rust
use loco_rs::prelude::*;

use crate::{mailers::post_mailer::PostMailer, models::post::Post};

pub struct NotifyCommentersJob;

impl Job for NotifyCommentersJob {
    type Args = Post;

    async fn perform(ctx: &AppContext, post: Post) -> Result<()> {
        for user in post.commenters().await? {
            PostMailer::updated(&post, &user).deliver_later(ctx).await?;
        }
        Ok(())
    }
}
```

Any other value goes in `Json`, the same type a handler uses:

```rust
#[derive(FilteredDebug, serde::Deserialize, serde::Serialize)]
pub struct ReportArgs {
    pub month: String,
}

pub struct ReportJob;

impl Job for ReportJob {
    type Args = Json<ReportArgs>;

    async fn perform(_ctx: &AppContext, Json(args): Json<ReportArgs>) -> Result<()> {
        let posts = Post::count().await?;
        tracing::info!(month = args.month, posts, "report");
        Ok(())
    }
}
```

`perform` runs with the app's database in scope. Override `queue()`, `max_retries()` and `retry_backoff()` for Rails' `queue_as` and `retry_on`.

### Secrets in arguments

The queue keeps the arguments as they were given, as Rails' queues do: in the queue table or in Redis, and in the file of `cargo loco jobs dump`. The log, `jobs list` and `jobs show` hide the ones with a filtered name; the queue itself does not. Pass a record or its id and read the value in `perform`:

```rust
use crate::models::user::User;

pub struct SyncAccountJob;

impl Job for SyncAccountJob {
    type Args = User; // queued as the user's id

    async fn perform(_ctx: &AppContext, user: User) -> Result<()> {
        sync_account(&user.email).await
    }
}

async fn sync_account(_email: &str) -> Result<()> {
    Ok(()) // call the other service here
}
```

Encrypt a secret column with [`#[encrypts]`](/docs/how-to/add-model#8-encrypt-a-column). If a job has carried a secret, delete it with `cargo loco jobs purge`, and the dump files with it.

## 3. Registration

The generator did this. A job written by hand needs the same line. Without it `perform_later` returns an error that names the line to add:

```rust
// src/app.rs, in `impl Hooks for App`
fn jobs(jobs: &mut Jobs) {
    jobs.register::<NotifyCommentersJob>();
}
```

## 4. Queue it

```rust
NotifyCommentersJob::perform_later(&ctx, &post).await?;
ReportJob::perform_later(&ctx, &Json(ReportArgs { month: "2026-01".into() })).await?;
```

`perform_now(&ctx, post)` runs it in place, without the queue.

## 5. Run the worker process

How you run workers depends on `workers.mode` (see [Choose a queue backend](/docs/how-to/choose-queue-backend)):

```sh
# BackgroundQueue mode: run a dedicated worker process
cargo loco start --worker

# or run server + worker in the same process
cargo loco start --server-and-worker
```

`BackgroundAsync` and `ForegroundBlocking` modes don't need a separate worker process — jobs run inside whichever process called `perform_later`.

## 6. Test it

`boot_test` keeps queued jobs in memory:

```rust
app.assert_enqueued_jobs(1);
app.perform_enqueued_jobs().await?;
app.assert_performed_jobs(1);
```

With `workers.mode: ForegroundBlocking`, which `loco new` writes in `config/test.yaml`, a job also runs before `perform_later` returns, and `perform_enqueued_jobs` finds nothing left to run. With `BackgroundQueue` it waits for that call.

See [request tests](/docs/how-to/request-tests#4-jobs-mails-and-tasks).

## Inside a transaction

A job queued inside a `transaction(..)` block starts only after the commit, and a rollback drops it:

```rust
transaction(async |_tx| {
    let post = post.change().set(Post::title, "New title").update().await?;
    NotifyCommentersJob::perform_later(&ctx, &post).await?; // starts after the commit, or never
    Ok::<_, Error>(())
})
.await?;
```

- **The queue is in the app's database** (`queue.uri` names the same PostgreSQL database or SQLite file): the job is a row the transaction writes. Post and job are stored together or not at all.
- **The queue is somewhere else** (another database, Redis, `BackgroundAsync`): the job is queued right after the outermost transaction commits, like Rails' `enqueue_after_transaction_commit`. If the process dies between the two, the job is lost. If the queue cannot be reached then, the block returns that error although the transaction has committed.

`perform_later` returns the job's id in both cases. In the second one it is the id the job is going to have, so `cargo loco jobs show` finds it only after the commit. For a `unique` job queued that way the id can turn out unused, when the same job was already waiting.

The same goes for `perform_all_later`, `set()` with a delay or a key, and mails sent with `deliver_later`. A job queued in a savepoint that is rolled back is dropped with it. Under a `db.begin()` guard, put the call in `tx.scope(async { .. }).await`; a guard alone is not the transaction statements run in. Under `ForegroundBlocking` a job runs inside `perform_later`, transaction or not.

## Delays, priorities, unique jobs, bulk

Options for one enqueue go in `set()`, as Active Job's `set(wait: ..)`:

```rust
use std::time::Duration;

NotifyCommentersJob::set().wait(Duration::from_secs(600)).perform_later(&ctx, &post).await?;
NotifyCommentersJob::set().queue("low").priority(50).perform_later(&ctx, &post).await?;

// adds nothing while a job with this key is still queued
let key = format!("notify:{}", post.id);
NotifyCommentersJob::set().unique(key).perform_later(&ctx, &post).await?;

// one round trip, all or nothing; returns the job ids in order
let posts = Post::query().all().await?;
let job_ids = NotifyCommentersJob::perform_all_later(&ctx, &posts).await?;
```

`wait_until` takes a time. A job never starts before it, and starts at the next poll after it. A higher `priority` runs first. With a delay, `perform_all_later` queues the jobs one by one, not all or nothing. `unique` needs the Postgres or SQLite queue and does not combine with a delay. The Redis queue refuses it; `BackgroundAsync` and `ForegroundBlocking` ignore the key and run every call.

## Retries

A job that returns `Err` fails at once, unless it says otherwise:

```rust
fn max_retries() -> u32 {
    5
}
fn retry_backoff() -> std::time::Duration {
    std::time::Duration::from_secs(10) // doubles per retry
}
```

This needs the Postgres or SQLite queue. A worker on Redis does not start while a registered job has `max_retries` above 0, and `BackgroundAsync` and `ForegroundBlocking` run a job once. On any backend a job can also run a second time when its worker dies or is stopped in the middle of it, also without `max_retries`; write jobs so that this does no harm. See [when a worker dies](/docs/how-to/choose-queue-backend#when-a-worker-dies) and [stopping a worker](/docs/how-to/choose-queue-backend#stopping-a-worker).

## Tags

Tags choose which worker process runs a job. A worker started with tags runs only jobs that have one of them, and a worker started without runs only jobs that have none. Declare them on the job:

```rust
fn tags() -> &'static [&'static str] {
    &["download"]
}
```

```sh
cargo loco start --worker download,network   # only jobs with one of these tags
```

## Reference

- `queue:` and `workers:` keys: [Configuration reference](/docs/reference/configuration#queue)
- `cargo loco start` and `jobs`: [CLI reference](/docs/reference/cli)
