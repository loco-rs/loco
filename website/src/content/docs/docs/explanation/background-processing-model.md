---
title: The background-processing model
description: Why perform_later works unmodified against Redis, Postgres, or SQLite, how the shared Driver trait keeps the two SQL backends in lockstep, and what priority and worker modes buy you.
sidebar:
  order: 5
---

Loco lets you write one `Job` implementation and one `perform_later` call site, then choose — by config, not by code change — whether jobs are durably queued in Redis, Postgres, or SQLite, or not durably queued at all. This page explains the design that makes that swap safe, not the step-by-step of adding a job (that's [Add a background job](/docs/how-to/add-worker)) or the exhaustive config keys (that's the [Configuration reference](/docs/reference/configuration#queue) and [Choose a queue backend](/docs/how-to/choose-queue-backend)).

## One trait, one call site, three backends

```rust
pub trait Job {
    type Args: JobArgs;
    async fn perform(ctx: &AppContext, args: Self::Args) -> Result<()>;
    // + queue(), tags(), max_retries(), retry_backoff(), job_name(),
    //   perform_later(), perform_all_later(), perform_now(), set()
}
```

You implement `Job::perform`, register the job in `Hooks::jobs`, and enqueue work with `MyJob::perform_later(&ctx, &args).await?`. Nothing in that call references which backend is active — that's decided entirely by `queue.kind` in config (`Redis` | `Postgres` | `Sqlite`), read at boot by `create_queue_provider`. This is the same "config over code" bias covered in [Why batteries included](/docs/explanation/why-batteries-included), applied to durability and delivery semantics: swapping backends is an operational decision (what's already running in your infrastructure, what latency/throughput profile you need), not a rewrite.

`perform_later` returns `Result<String>` — the job's id — rather than `Result<()>`. That return value matters because it's what you'd hand to `cargo loco jobs cancel`/`requeue` or log for later correlation; treat any `perform_later` call site that discards its return value as intentionally choosing not to track the job, not as the only option.

The batch form, `perform_all_later`, follows the same contract for many jobs at once: one `Vec` of ids back, in input order, and one round trip to the queue instead of one per job. Each built-in provider implements `QueueProvider::enqueue_batch` atomically — a single transaction on Postgres/SQLite, a `MULTI`/`EXEC` pipeline on Redis — so a batch either fully enqueues or leaves nothing behind. The trait has a default `enqueue_batch` that loops over `enqueue`, so a third-party provider keeps compiling and gets the batch semantics without the atomicity until it overrides the method. This mirrors Rails' `ActiveJob.perform_all_later`, which falls back to individual enqueues on adapters without bulk support.

## At least once

A queued job runs at least once, and in rare cases twice. Each worker process keeps a heartbeat in the queue's database, as Solid Queue's do. When a process stops writing it, another worker returns its jobs to the queue. Nobody can tell from outside how far such a job had come, so it starts again from the beginning. The alternative, not to run it again, loses work silently. That is why a job should do no harm when it runs twice.

The heartbeat belongs to the process and not to the job, and has a thread of its own. How long a job runs, or whether it ever yields, says nothing about whether its worker is alive. See [when a worker dies](/docs/how-to/choose-queue-backend#when-a-worker-dies).

A job queued in a database transaction follows that transaction: see [inside a transaction](/docs/how-to/add-worker#inside-a-transaction).

## The two SQL backends share one implementation

Postgres and SQLite queueing used to be two independent, parallel implementations that had to be kept in sync by hand. As of the 1.0 line they're de-duplicated behind one internal `Driver` trait:

```rust no-syntax-check="trait sketch with `...` standing in for the real types"
trait Driver {
    type Pool;
    fn idle_count(pool: &Self::Pool) -> ...;
    async fn dequeue(pool: &Self::Pool, tags: &[String], claim: ...) -> ...;
    async fn complete_job(pool: &Self::Pool, id: ..., interval: ..., claim: ...) -> ...;
    async fn fail_job(pool: &Self::Pool, id: ..., error: ..., claim: ...) -> ...;
    // + complete_and_dequeue(), record_attempt(), retry_job(), heartbeat()
}
```

The `Job` model, the polling/registration loop (`JobRegistry`), panic-catching around `perform`, and the run-loop machinery all live once, generic over `Driver`. `PgDriver` and `SqliteDriver` only need to supply the database operations above plus a pool type — everything else (worker registration, tag filtering, graceful cancellation) is shared code, not two copies that can drift. This is why Postgres and SQLite have identical *behavior* (same admin operations, same priority semantics, same job lifecycle) even though the underlying SQL is necessarily different — one uses `FOR UPDATE SKIP LOCKED` for concurrent dequeue, the other claims a job with a single `UPDATE`, which SQLite runs one at a time. Redis, being architecturally different (no SQL, no row locking), keeps its own independent run loop rather than implementing `Driver` — but is still held to the same external contract (the same `Queue` API, the same job lifecycle, the same admin operations) from the outside.

That shared contract is what lets `cargo loco jobs list|show|cancel|tidy|purge|dump|import|retry|requeue` work regardless of which backend is configured, Redis included. A few options need a SQL queue: unique jobs, automatic retries (`max_retries`) and `retention`.

## Priority: one semantic, three storage strategies

All three backends dequeue by priority first, then by age: a higher `i32` priority value is more urgent, ties break by earlier `run_at`, then by a stable job id. How each backend *stores* that ordering differs with its storage model, which is worth understanding since it explains the backends' relative strengths:

- **Postgres / SQLite** add a `priority` column and an `ORDER BY priority DESC, run_at, id` on dequeue (existing pre-1.0 tables are auto-migrated to add the column). This is a natural fit for a row store with a query planner.
- **Redis** has no query planner to lean on, so priority is encoded structurally: jobs live in a sorted set (ZSET) scored by *negative* priority, so the highest-priority job sorts first under `ZRANGE`'s ascending order — with `run_at`/id used as an explicit tie-break in the dequeue logic, since the score alone can't carry three levels of ordering.

Redis additionally reads **named queues** in order: `default`, `mailer` and `notifications` first, then those you list in `queue.queues`. `Job::queue()` routes a job into one. This is a coarser-grained tool than per-job priority: every worker takes jobs from the first queue that has one ready, while `priority` decides the order *within* that queue. The Postgres and SQLite queues keep the name with the job and order by `priority` alone.

## Worker modes: trading durability for simplicity

`workers.mode` is a separate axis from the queue backend — it decides whether a persistent queue is even in the picture:

| Mode | Durable across restarts? | Where jobs run | Typical use |
|---|---|---|---|
| `BackgroundQueue` (default) | yes | a separate worker process/thread, dequeuing from the configured `queue:` backend | production |
| `ForegroundBlocking` | n/a — runs inline | the calling request/task, synchronously | tests, where you want deterministic execution before asserting on side effects |
| `BackgroundAsync` | no — lost on restart | `tokio::spawn` in the same process | low-stakes, best-effort work where standing up a queue backend isn't worth it |

At most [`workers.max_concurrent_jobs`](/docs/reference/configuration#workers) `BackgroundAsync` jobs run at once in a process, and any number may wait for their turn, as with Rails' async adapter. A delayed job lines up when its time comes. Rails runs one job per processor. Loco's default is five for each, because a job that waits for a mail server or the database holds no thread, and on a machine with one processor a single slow answer would otherwise stop every other job.

A `BackgroundAsync` job lives only as long as its process. A process that ends, be it the server or a `cargo loco task`, waits up to [`shutdown_timeout`](/docs/reference/configuration#shutdown_timeout) (25 seconds by default) for the jobs that are running or waiting for their turn, then logs an error `job lost` with the name of each job it did not finish, delayed ones included. After a crash or a `SIGKILL` there is no such line.

The reason this is a mode switch rather than a code difference is the same reason the backend is a config switch: `perform_later` and `perform` don't change, so a job written and tested under `ForegroundBlocking` behaves identically once the app is switched to `BackgroundQueue` in production — the only thing that changes is *when* and *where* `perform` actually executes, not its logic.

## Which database a job uses

A job runs on the database of the app it was enqueued with, in every mode: `perform_later(&ctx, ..)` runs `perform` on `ctx`'s database, even when the code around the call is using another one. A task run with `Tasks::run(&ctx, ..)` does the same. Under `ForegroundBlocking`, a job enqueued inside an open transaction on that database runs in the transaction and sees its uncommitted rows.

## Spawning a task yourself

Each request, task and job runs with the app's database as the one ORM calls use when no executor is named (`loco_orm::Current`). That is task-local state, as is the request's clock, and `tokio::spawn` carries neither over: a future spawned from a handler has no database in scope, so an ORM call in it that names none with `.on(&db)` fails with "no database in scope", and it reads the wall clock even in a test that has called `travel_to`. `loco_rs::spawn` has the same signature as `tokio::spawn` and runs the future on the caller's database and clock:

```rust
let handle = loco_rs::spawn(async move {
    // runs on the handler's database
    Post::find(id).await
});
```

Inside a `transaction(..)` block the spawned task gets the pool behind the transaction, not the transaction itself, like a new thread checking out its own connection in Rails. It does not see the block's uncommitted writes, and its own writes are not rolled back with the block. In a test it uses the test's connection, and is rolled back with the test. A spawned task is still not a job: it is not durable or retried, so work that must happen goes through a worker. `cargo loco doctor` warns about a bare `tokio::spawn` whose future reaches the ORM.

## Choosing a backend

There's no universally correct choice — the three backends trade off along real infrastructure axes:

- **Redis** — named queues, no schema to manage; a good default if Redis is already part of your stack.
- **Postgres** — no new infrastructure if your app's primary database is already Postgres, and `FOR UPDATE SKIP LOCKED` lets many workers claim jobs at the same time.
- **SQLite** — zero extra infrastructure at all, good for small deployments or local development; one connection writes at a time, which makes it less suited to a large number of concurrent workers than the other two.

See [Choose a queue backend](/docs/how-to/choose-queue-backend) for the concrete config for each, and the [Configuration reference](/docs/reference/configuration#queue) for every field and its default.
