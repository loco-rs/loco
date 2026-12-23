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

impl Job for ReportJob {
    type Args = Json<ReportArgs>;

    async fn perform(ctx: &AppContext, Json(args): Json<ReportArgs>) -> Result<()> {
        build_report(ctx, &args.month).await
    }
}
```

`perform` runs with the app's database in scope. Override `queue()`, `max_retries()` and `retry_backoff()` for Rails' `queue_as` and `retry_on`.

## 3. Registration

The generator did this. A job written by hand needs the same line, or a worker cannot run it:

```rust
impl Hooks for App {
    // ..
    fn jobs(jobs: &mut Jobs) {
        jobs.register::<NotifyCommentersJob>();
    }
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

See [request tests](/docs/how-to/request-tests#4-jobs-mails-and-tasks).

## Delays, priorities, unique jobs, bulk

Options for one enqueue go in `set()`, as Active Job's `set(wait: ..)`:

```rust
DownloadJob::set().wait(Duration::from_secs(600)).perform_later(&ctx, &args).await?;
DownloadJob::set().queue("low").priority(50).perform_later(&ctx, &args).await?;

// adds nothing while a job with this key is still queued
DownloadJob::set().unique(format!("download:{id}")).perform_later(&ctx, &args).await?;

// one round trip, all or nothing; returns the job ids in order
let job_ids = DownloadJob::perform_all_later(&ctx, &args_list).await?;
```

`wait_until` takes a time, and a higher `priority` runs first. `unique` needs the Postgres or SQLite queue and does not combine with a delay.

## Tags

Tags choose which worker process runs a job. Declare them on the job:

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
