# Recipe: background jobs

Loco's `Job` is Rails' Active Job. Use it when an HTTP request must return
before the work finishes: sending email, generating thumbnails, calling a slow
third party, fanning out webhooks.

**`tokio::spawn` is never the alternative.** A spawned future is not durable,
not retried, not observable, and dies with the process. If you are reaching for
it, you want a job.

For in-process concurrency that is not a job (fanning out inside a handler, a
loop an initializer starts), use `loco_rs::spawn`, not `tokio::spawn`. A tokio
task does not inherit the request's database scope or clock, so the ORM calls in
it fall back to the process default and a test's `travel_to` does not reach it;
`loco_rs::spawn` runs the future on the caller's database and clock. Inside a `transaction(..)` block the task gets the transaction's pool,
not the transaction, so it does not see the block's uncommitted writes.
`cargo loco doctor` flags a bare `tokio::spawn` whose future reaches the ORM.

```sh
cargo loco generate job notify_commenters
```

This writes `src/jobs/notify_commenters_job.rs` (`NotifyCommentersJob`), a test
in `tests/jobs/`, and registers the job in `src/app.rs`. As in Rails, the name
gets a `_job` suffix.

## The job

A job is a plain struct with a `Job` impl. Its argument is one typed value,
`type Args`:

```rust
use loco_rs::prelude::*;

use crate::mailers::post::PostMailer;
use crate::models::posts::Post;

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

**Pass the record, not its id.** A model argument is queued as its global id
(`gid://<app>/Post/42`) and loaded again just before `perform` runs, so the job
sees the row as it is then, not a stale snapshot. If the row is gone by then,
the job fails with `Error::NotFound`. `perform` runs with the app's database
in scope, so ORM calls need no `ctx.db`.

A plain value goes in `Json`, the same wrapper a handler uses:

```rust
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

pub struct ResizeJob;

#[derive(Debug, Deserialize, Serialize)]
pub struct ResizeArgs {
    pub upload_id: i64,
    pub width: u32,
}

impl Job for ResizeJob {
    type Args = Json<ResizeArgs>;

    async fn perform(_ctx: &AppContext, Json(args): Json<ResizeArgs>) -> Result<()> {
        tracing::info!(upload_id = args.upload_id, width = args.width, "resizing");
        Ok(())
    }
}
```

Keep `Json` arguments to ids and small values; a struct copied into the queue
goes stale.

Register every job in `src/app.rs` (the generator does this for you):

```rust no-syntax-check="a trait method shown outside its impl block"
fn jobs(jobs: &mut Jobs) {
    jobs.register::<NotifyCommentersJob>();
}
```

An unregistered job is queued but never run. `cargo loco doctor --wiring`
lists any `impl Job` missing from `Hooks::jobs`.

## Enqueue it

```rust no-syntax-check="call statements, not items"
// in a handler, after the write it depends on
NotifyCommentersJob::perform_later(&ctx, &post).await?;
ResizeJob::perform_later(&ctx, &Json(ResizeArgs { upload_id, width: 640 })).await?;

// run it here and now, skipping the queue
NotifyCommentersJob::perform_now(&ctx, post).await?;
```

Optional trait methods:

```rust no-syntax-check="trait methods shown outside their impl block"
fn queue() -> Option<&'static str> { Some("critical") } // default: "default"
fn max_retries() -> u32 { 5 }                         // see Retries below
```

## `BackgroundWorker`: unique, delayed and bulk enqueues

`BackgroundWorker`, the older trait under `src/workers/` (`cargo loco generate
worker`), still works and is registered in `Hooks::connect_workers`. Its args
are a serde struct, so pass ids and re-load. Reach for it only when you need
what `Job` does not offer yet: unique keys, delays, priorities, and enqueueing
many jobs at once:

```rust no-syntax-check="call statements, not items"
OnboardingWorker::perform_later(&ctx, OnboardingWorkerArgs { user_id }).await?;

// one round trip, one transaction, atomic on every backend; returns one id
// per job, in input order
let job_ids = OnboardingWorker::perform_all_later(&ctx, args_list).await?;

// same, with a priority per job (None = default)
OnboardingWorker::perform_all_later_with_priority(
    &ctx,
    vec![(a, Some(100)), (b, None)],
)
.await?;
```

Calling `perform_later` in a loop to enqueue N jobs costs N round trips and
leaves the queue half-populated if one of them fails.

## Unique jobs (`BackgroundWorker`)

To collapse repeat enqueues of the same work (a webhook storm, a "recompute X"
trigger), enqueue with a key:

```rust no-syntax-check="a call statement, not an item"
// perform_later_unique(ctx: &AppContext, args: A, key: String) -> Result<String>
OnboardingWorker::perform_later_unique(
    &ctx,
    OnboardingWorkerArgs { user_id: user.id.into_inner() },
    format!("onboarding:{}", user.id),
)
.await?;
```

While a job of the same worker with the same key is still **queued**, a repeat
call adds nothing and returns that job's id. Once it starts running, a new one
can queue, so work that arrives mid-run is not lost. A unique index enforces
this, so concurrent callers share one job. Postgres and SQLite queues only:
Redis returns an error. In `ForegroundBlocking` / `BackgroundAsync` modes it
runs like `perform_later`. The lower-level form is
`queue.enqueue_unique(class, queue, args, tags, priority, key)`.

Retries keep the rule. When a unique job fails, or the reaper picks it up,
while a twin with the same key is already queued, it is cancelled rather than
requeued, because the twin does the same work. `retry_failed` leaves such a job
`failed`.

## Delayed jobs (`BackgroundWorker`)

To run a job later, not as soon as a worker is free:

```rust no-syntax-check="call statements, not items"
// perform_in(ctx: &AppContext, args: A, delay: std::time::Duration) -> Result<String>
ReminderWorker::perform_in(&ctx, ReminderArgs { user_id }, Duration::from_secs(600)).await?;
// perform_at(ctx: &AppContext, args: A, run_at: DateTime<Utc>) -> Result<String>
ReminderWorker::perform_at(&ctx, ReminderArgs { user_id }, invoice.due_at).await?;
```

A `run_at` in the past means "now". Do not model this with a scheduler entry
plus a "due" column.

| Mode | Behaviour |
|---|---|
| `BackgroundQueue` | stored with `run_at`, invisible to workers until due; durable |
| `ForegroundBlocking` | **runs immediately, the delay is ignored**, so tests see the side effect synchronously |
| `BackgroundAsync` | sleeps in-process until `run_at`, then runs; not durable, lost on restart |

On SQLite `run_at` is stored to the whole second (rounded down), so a sub-second delay
runs as soon as a worker polls.

`run_at` comes from the wall clock, not `ctx.clock`: the DB or a separate worker
process decides when it is due. The lower-level form is
`queue.enqueue_at(class, queue, args, tags, priority, run_at)`. A custom
`QueueProvider` that does not override `enqueue_at` rejects future jobs rather
than running them early.

Redis limit: workers scan at most 1000 entries per queue by priority, so more
than 1000 not-yet-due jobs at or above a due job's priority delay that job
until they fall due. Prefer Postgres or SQLite when you schedule many jobs far
ahead.

## Retries: return `Err`, set the policy on the job

A loop with `tokio::time::sleep` and an attempt counter adds no dependency and
is still wrong — it blocks a worker slot, loses state on restart, and silently
swallows the failure when the counter runs out. **Return `Err` and let the queue
retry.** The retry policy is two optional trait methods on the job (or worker):

```rust no-syntax-check="trait methods shown outside their impl block"
fn max_retries() -> u32 { 5 }              // default 0: the first failure is final
fn retry_backoff() -> std::time::Duration { // default 5s; doubles per retry, capped at 1h
    std::time::Duration::from_secs(10)
}
```

Postgres and SQLite queues only, in `BackgroundQueue` mode. Registering a job
or worker with `max_retries() > 0` on Redis is an error. Each failure is counted
in the job's `attempts`, next to its `last_error`.

## Finished jobs pile up

Postgres and SQLite queues keep finished jobs forever. Set `retention` to
delete them; each status is optional and `queued`/`processing` are never
touched:

```yaml
queue:
  kind: Postgres
  retention:
    completed_days: 7
    failed_days: 30
```

## Long jobs and the reaper

With a `reaper` on the queue config, jobs stuck in `processing` longer than
`age_minutes` are requeued, on the assumption their worker died. A running job
heartbeats automatically (four times per `age_minutes`), so a long job that is
still alive is not reaped. There is no heartbeat code to write; set the reaper:

```yaml
queue:
  kind: Postgres
  reaper:
    age_minutes: 10
    interval_seconds: 60
```

## Execution mode

`config/<env>.yaml` decides whether jobs run in-process or through a real queue:

```yaml
workers:
  mode: BackgroundQueue     # BackgroundAsync | ForegroundBlocking
```

| Mode | Behaviour | Use for |
|---|---|---|
| `BackgroundQueue` | persisted to Redis/Postgres/SQLite, processed by a worker process | production |
| `BackgroundAsync` | in-process async, not durable | simple dev |
| `ForegroundBlocking` | runs inline, synchronously | tests — makes assertions deterministic |

Run the worker process:

```sh
cargo loco start --worker      # workers only
cargo loco start --server-and-worker
cargo loco start --all         # server + worker + the `scheduler:` jobs
```

Plain `cargo loco start` is the server only: in `BackgroundQueue` mode it
enqueues jobs and nothing runs them. If jobs enqueue but never execute, the
worker process is not running — that is the usual cause, not a code bug. Put
the right command in the README and the Procfile/Dockerfile.

A job that opens a transaction holds one pool connection until it commits,
including while it waits on HTTP calls or on a lock (`pg_advisory_xact_lock`).
Each concurrently running job can hold one, so keep `database.max_connections`
above the number of jobs that can run at once plus what the web server needs,
and do slow network I/O outside the transaction where you can. A pool that is
too small shows up as `could not obtain a connection from the pool` after `connect_timeout`
(500 ms by default), on requests unrelated to the job.

## Testing

Set `ForegroundBlocking` in `config/test.yaml` so `perform_later` completes
before the assertion runs. Otherwise the test races the queue. To test the
work itself, call `perform_now` and assert on what it changed.
