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
it fail with "no database in scope" and a test's `travel_to` does not reach it;
`loco_rs::spawn` runs the future on the caller's database and clock. Inside a `transaction(..)` block the task gets the transaction's pool,
not the transaction, so it does not see the block's uncommitted writes. In a
test it uses the test's connection and is rolled back with the test.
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

use crate::mailers::post_mailer::PostMailer;
use crate::models::post::Post;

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
the job fails with `Couldn't find Post with 'id'=42`. `perform` runs with the app's database
in scope, so ORM calls need no `ctx.db`.

A plain value goes in `Json`, the same wrapper a handler uses:

```rust
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

pub struct ResizeJob;

#[derive(FilteredDebug, Deserialize, Serialize)]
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
goes stale. Never pass a password or a token: the queue and `cargo loco jobs
dump` keep the arguments in clear. Pass the record or its id.

Register every job in `src/app.rs` (the generator does this for you):

```rust
fn jobs(jobs: &mut Jobs) {
    jobs.register::<NotifyCommentersJob>();
}
```

`perform_later` of an unregistered job is an error that names the line to
add. `cargo loco doctor --wiring` lists any `impl Job` missing from `Hooks::jobs`.

## Enqueue it

```rust
// in a handler, after the write it depends on
NotifyCommentersJob::perform_later(&ctx, &post).await?;
ResizeJob::perform_later(&ctx, &Json(ResizeArgs { upload_id: 1, width: 640 })).await?;

// run it here and now, skipping the queue
NotifyCommentersJob::perform_now(&ctx, post).await?;
```

Optional trait methods:

```rust
fn queue() -> Option<&'static str> { Some("critical") } // default: "default"
fn max_retries() -> u32 { 5 }                         // see Retries below
```

Declare tags to choose which worker processes run a job:
`fn tags() -> &'static [&'static str] { &["images"] }` and
`cargo loco start --worker images`. A worker started without tags runs only
jobs that have none.

## Options for one enqueue: `set()`

Active Job's `set(wait:, queue:, priority:)`, chained before `perform_later`:

```rust
use std::time::Duration;

let tomorrow = ctx.clock.now() + Duration::from_secs(86_400);
NotifyCommentersJob::set().wait(Duration::from_secs(600)).perform_later(&ctx, &post).await?;
NotifyCommentersJob::set().wait_until(tomorrow).perform_later(&ctx, &post).await?;
NotifyCommentersJob::set().queue("low").priority(100).perform_later(&ctx, &post).await?;
```

A higher `priority` runs first; the default is 0. `perform_later` returns the
job's id.

## Inside a transaction

`perform_later` inside a `transaction(..)` block is safe: the job starts after
the commit and is dropped on rollback, as are `perform_all_later`, `set()` and
`deliver_later`. A queue in the app's own database stores the job as part of the
transaction; any other queue gets it right after the commit. The returned id is
the one the job will have. A `db.begin()` guard needs
`tx.scope(async { .. }).await` around the call. Under `ForegroundBlocking` the job
runs inside `perform_later` all the same.

Do not wait inside the block for what the job does: it has not started.

## From a model callback

A callback gets no `ctx`; `AppContext::current()` is the app of the request, job
or task that runs it:

```rust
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

pub struct NewCommentJob;

impl Job for NewCommentJob {
    type Args = Comment;

    async fn perform(_ctx: &AppContext, comment: Comment) -> Result<()> {
        tracing::info!(id = %comment.id, "new comment");
        Ok(())
    }
}
```

Outside an app (a bare `tokio::spawn`, a test that is not in `app.scope(..)`)
`current()` is an error that says so. Where you have a `ctx`, pass it.

## Many jobs at once

```rust
let args_list = [320, 640].map(|width| Json(ResizeArgs { upload_id: 1, width }));

// one round trip, one transaction, atomic on every backend; returns one id
// per job, in input order
let job_ids = ResizeJob::perform_all_later(&ctx, &args_list).await?;

// same, with a priority per job
ResizeJob::set()
    .priority_by(|Json(args)| if args.width < 200 { 100 } else { 0 })
    .perform_all_later(&ctx, &args_list)
    .await?;
```

Calling `perform_later` in a loop to enqueue N jobs costs N round trips and
leaves the queue half-populated if one of them fails. With `wait` or
`wait_until` the jobs are queued one by one.

## Unique jobs

To collapse repeat enqueues of the same work (a webhook storm, a "recompute X"
trigger), enqueue with a key:

```rust
NotifyCommentersJob::set()
    .unique(format!("notify:{}", post.id))
    .perform_later(&ctx, &post)
    .await?;
```

While the same job with the same key is still **queued**, a repeat
call adds nothing and returns that job's id. Once it starts running, a new one
can queue, so work that arrives mid-run is not lost. A unique index enforces
this, so concurrent callers share one job. Postgres and SQLite queues only:
Redis returns an error. In `ForegroundBlocking` / `BackgroundAsync` modes the
job always runs. `unique` with a delay or with `perform_all_later` is an error.

Retries keep the rule. When a unique job fails, or comes back from a dead worker,
while a twin with the same key is already queued, it is cancelled rather than
requeued, because the twin does the same work. `retry_failed` leaves such a job
`failed`.

## Delayed jobs

`wait` and `wait_until` run a job later, not as soon as a worker is free. A
time in the past means "now". Do not model this with a scheduler entry plus a
"due" column.

| Mode | Behaviour |
|---|---|
| `BackgroundQueue` | stored with `run_at`, invisible to workers until due; durable |
| `ForegroundBlocking` | **runs immediately, the delay is ignored**, so tests see the side effect synchronously |
| `BackgroundAsync` | sleeps in-process until `run_at`, then runs; not durable, lost on restart |

A job never starts before its time on any backend; it starts at the first poll
after it.

`wait` counts from `ctx.clock`, but the database or a separate worker process
decides by its own clock when the job is due. A custom `QueueProvider` that does not override
`enqueue_at` rejects future jobs rather than running them early.

Redis limit: workers scan at most 1000 entries per queue by priority, so more
than 1000 not-yet-due jobs at or above a due job's priority delay that job
until they fall due. Prefer Postgres or SQLite when you schedule many jobs far
ahead.

## Retries: return `Err`, set the policy on the job

A loop with `tokio::time::sleep` and an attempt counter adds no dependency and
is still wrong — it blocks a worker slot, loses state on restart, and silently
swallows the failure when the counter runs out. **Return `Err` and let the queue
retry.** The retry policy is two optional trait methods on the job:

```rust
fn max_retries() -> u32 { 5 }              // default 0: the first failure is final
fn retry_backoff() -> std::time::Duration { // default 5s; doubles per retry, capped at 1h
    std::time::Duration::from_secs(10)
}
```

Postgres and SQLite queues only, in `BackgroundQueue` mode. Registering a job
with `max_retries() > 0` on Redis is an error. Each failure is counted
in the job's `attempts`, next to its `last_error`.

## Finished jobs pile up

The Postgres and SQLite queues keep finished jobs forever. Set `retention` to
delete them; each status is optional and `queued`/`processing` are never
touched. On Redis they expire by default, completed and cancelled ones after a
day and failed ones after 180; `retention` changes that:

```yaml
queue:
  kind: Postgres
  uri: "<%= get_env(name='DATABASE_URL', default='postgres://localhost:5432/mydb') %>"
  retention:
    completed_days: 7
    failed_days: 30
```

## A job can run twice

When a worker process is killed, another one puts its jobs back in the queue
after 5 minutes without a heartbeat. This is always on, for all three backends;
there is no heartbeat code to write and no `reaper` to set. The job starts again
from the beginning, although it may have done part or all of its work. **Write
`perform` so that a second run does no harm**: look first whether the work is
done, use `find_or_create_by` on a column with a unique index, pass an idempotency key to a payment provider.

A long job on a live worker is never taken over. A job whose worker dies 4 times
in a row is marked `failed`.

The defaults:

```yaml
queue:
  kind: Postgres
  uri: "<%= get_env(name='DATABASE_URL', default='postgres://localhost:5432/mydb') %>"
  process:
    heartbeat_interval_seconds: 60
    alive_threshold_seconds: 300
    max_recoveries: 3
```

## Execution mode

`config/<env>.yaml` decides whether jobs run in-process or through a real queue:

```yaml
workers:
  mode: BackgroundQueue     # BackgroundAsync | ForegroundBlocking
  # max_concurrent_jobs: 20 # BackgroundAsync only; default 5 per processor
```

| Mode | Behaviour | Use for |
|---|---|---|
| `BackgroundQueue` | persisted to Redis/Postgres/SQLite, processed by a worker process | production |
| `BackgroundAsync` | in-process async, not durable; at most `max_concurrent_jobs` at once, the others wait; a process that ends waits up to `shutdown_timeout` for the jobs that are due, then logs `job lost` for each unfinished one | simple dev |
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

At shutdown, jobs in progress get `shutdown_timeout` (25 s, top level of the
config, counted from the signal and shared with requests) to finish; then they
stop and go back to the queue. The platform must wait longer before it kills the
process: Kubernetes waits 30 s, but `docker stop` only 10 s, so raise that
(`docker stop -t 30`, `stop_grace_period: 30s`) or lower the setting. A killed worker's
jobs come back about 5 minutes later, and that counts towards `max_recoveries`. A job must not block its thread either: wrap blocking work in
`tokio::task::spawn_blocking(..).await`, or it stops the other jobs, and with
`--server-and-worker` the requests too.

A job that opens a transaction holds one pool connection until it commits,
including while it waits on HTTP calls or on a lock (`pg_advisory_xact_lock`).
Each concurrently running job can hold one, so keep `database.max_connections`
above the number of jobs that can run at once plus what the web server needs,
and do slow network I/O outside the transaction where you can. A pool that is
too small shows up as `could not obtain a connection from the pool` after `connect_timeout`
(5 seconds by default), on requests unrelated to the job.

## Testing

Set `ForegroundBlocking` in `config/test.yaml` so `perform_later` completes
before the assertion runs. Otherwise the test races the queue. To test the
work itself, call `app.scope(MyJob::perform_now(&app.ctx, args)).await?` and
assert on what it changed; without `app.scope(..)` its queries find no database.
