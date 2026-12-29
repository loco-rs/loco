---
title: Choose a queue backend
description: Pick Redis, Postgres, or SQLite for background jobs, configure it, and pick a worker mode.
sidebar:
  order: 21
---

Goal: decide how background jobs (see [Add a background job](/docs/how-to/add-worker)) are enqueued, stored, and processed, and configure it.

## 1. Pick a worker mode

`workers.mode` controls whether jobs go through a persistent queue at all:

```yaml
# config/development.yaml
workers:
  mode: BackgroundQueue # default. Options: BackgroundQueue | ForegroundBlocking | BackgroundAsync
```

| Mode | Needs a `queue:` backend? | Behavior |
|---|---|---|
| `BackgroundQueue` (default) | yes | Enqueues to the configured provider; a separate worker process (or thread) dequeues and runs jobs. Survives restarts. |
| `ForegroundBlocking` | no | Runs the job inline, blocking the caller until it finishes. Used in tests. |
| `BackgroundAsync` | no | `tokio::spawn`s the job in the same process. No external store — jobs are lost on crash/restart. A process that ends waits up to `shutdown_timeout` for the jobs that are due and logs `job lost` for each one it did not finish. At most `workers.max_concurrent_jobs` run at once (default: 5 for each processor); the others wait. |

If you only need `BackgroundAsync` or `ForegroundBlocking`, you can stop here — skip the `queue:` config entirely.

The `loco new` wizard asks for this up front, offering `Async`, `Queue: Redis`, `Queue: Postgres`, `Queue: SQLite`, or `Blocking`; picking one of the three `Queue: *` options wires up the matching `workers.mode: BackgroundQueue` config, `queue.kind`, and Cargo feature (`postgres`, `sqlite` or `redis`) for you.

## 2. Pick and configure a backend

All three backends share the same `perform_later` API and priority semantics. To switch, change the config and the Cargo feature. The Redis queue has no [retries](/docs/how-to/add-worker#retries) and no `unique` jobs: a worker on Redis does not start while a registered job has `max_retries` above 0. Set `queue.kind` in your environment YAML:

### Redis

```yaml
queue:
  kind: Redis
  uri: "<%= get_env(name='REDIS_URL', default='redis://127.0.0.1') %>"
  dangerously_flush: false # true runs FLUSHDB on boot: the whole Redis database, not only the queue — dev/test only
  queues: [reports, exports] # optional: more named queues, read in this order after the default ones
  num_workers: 2 # concurrent job handlers
```

Requires the `redis` Cargo feature, which is **not** in the default feature set:

```toml
loco-rs = { version = "...", features = ["redis"] }
```

`setup()` is a no-op for Redis — there's no schema to create.

### Postgres

```yaml
queue:
  kind: Postgres
  uri: "<%= get_env(name='PGQ_URL', default='postgres://localhost:5432/mydb') %>"
  dangerously_flush: false
  enable_logging: false
  max_connections: 10
  min_connections: 1
  connect_timeout: 5000 # ms
  idle_timeout: 300000 # ms
  poll_interval_sec: 1
  enable_listen_notify: true
  num_workers: 2
```

Requires the `postgres` Cargo feature, which is **not** in the default feature set. An app whose database is Postgres has it already. Jobs live in a `pg_loco_queue` table; `cargo loco db migrate` and `db prepare` create the table, and so does the first enqueue or the first worker, whichever comes first. Any number of processes can do so at the same time. When `queue.uri` names another database than the app's, `db create` and `db prepare` create that database too. Columns an older version lacks are added in the same way.

A job queued in the process that runs the workers, as in `cargo loco start --server-and-worker`, starts at once, or right after the commit when it was queued in a transaction. On SQLite and Redis, workers in other processes find it when they next look at the queue. On Postgres they are told of it.

A process that queues jobs sends a `NOTIFY` after they are stored, never inside your transaction, and at most every 10 milliseconds. One that ends right after queueing a job, such as a task, may end before it is sent. Worker processes `LISTEN`, so a job need not wait for the next poll, and only workers whose tags match are told. Workers still look at the queue every `poll_interval_sec`, so a lost notice delays a job and never loses it.

- **Connections:** each worker process opens one more connection to the server, outside `max_connections`, and closes it at shutdown. Its heartbeat has another one. Count both in when you set the server's limit. `max_connections` is for the queue alone, on top of `database.max_connections`, in every process that queues or runs jobs. More workers than that share the connections, as a job holds none while it runs.
- **PgBouncer in transaction mode** passes no notices on. A worker finds that out when it starts, logs one warning, and relies on `poll_interval_sec`. Set `enable_listen_notify: false` to turn notices off, or give the workers a `uri` that goes to the server directly.

In the `status` column a waiting job is `ready` and a running one `running` (Loco 1.x wrote `queued` and `processing`, which are still read); `cargo loco jobs` calls them `queued` and `processing`. The SQLite queue stores the same.

### SQLite

```yaml
queue:
  kind: Sqlite
  uri: "<%= get_env(name='SQLTQ_URL', default='sqlite://loco_development.sqlite?mode=rwc') %>"
  dangerously_flush: false
  poll_interval_sec: 1
  num_workers: 2
  # remaining keys identical to Postgres, except enable_listen_notify
```

Running one server on SQLite? See [Run SQLite in production](/docs/how-to/run-sqlite-in-production) for the connection defaults (WAL, `busy_timeout`) the queue's pool gets, how to override them with `queue.pragmas`, and how to back the file up.

Requires the `sqlite` Cargo feature (on by default). Jobs live in a `sqlt_loco_queue` table, created in the same way as on Postgres. A worker claims a job with a single `UPDATE`, since SQLite has no `SELECT ... FOR UPDATE SKIP LOCKED`.

The upshot: the `postgres`, `sqlite` and `redis` features each build in their queue. Which of them runs is a runtime choice: `queue.kind: Postgres | Sqlite | Redis`. For the exhaustive key list (defaults included), see [Configuration reference → queue](/docs/reference/configuration#queue). For flag names and how to trim the default feature set, see [Feature flags reference](/docs/reference/feature-flags).

## 3. Run the worker process

```sh
cargo loco start --worker           # dedicated worker process
cargo loco start --server-and-worker # server + worker, one process
```

See [Add a background job](/docs/how-to/add-worker#tags) for tag filtering.

## Priority queues

All three backends support per-job priority: higher `priority` (a full `i32`) is dequeued first; ties break by earlier `run_at`, then by job id. Set it when enqueueing:

```rust
NotifyCommentersJob::set().priority(100).perform_later(&ctx, &post).await?;
```

To enqueue many jobs in one round trip, use `perform_all_later`; `set().priority_by(|args| ..)` gives each job its own priority. All three backends enqueue the batch atomically — one transaction on Postgres/SQLite, one `MULTI`/`EXEC` block on Redis — so either every job is enqueued or none are. Jobs with a delay (`wait`) are queued one by one. See [Add a background job](/docs/how-to/add-worker#delays-priorities-unique-jobs-bulk).

Redis additionally has **named** queues: `Job::queue()` picks which one a job lands in, and a worker takes jobs from the first queue that has one ready. The order is `default`, `mailer`, `notifications`, then the others you list in `queue.queues`. List every other name your jobs use, or no worker looks at it. Between queues that order counts, and `priority` only within one.

## Managing jobs from the CLI

`cargo loco jobs` works with all three backends:

```sh
cargo loco jobs cancel --name <NAME>
cargo loco jobs tidy                 # delete completed/cancelled jobs
cargo loco jobs purge --max-age 90    # delete old completed/failed/cancelled jobs (add --status queued to include unfinished ones)
cargo loco jobs dump -f <folder>
cargo loco jobs import -f <file>      # queue every job in the file to run now
cargo loco jobs requeue --from-age 60 # move jobs "processing" for over 60 minutes back to "queued"
```

- `requeue` also takes jobs that a live worker is running, which then run a second time. Without `--from-age` it takes every `processing` job. On Redis the minutes count from when the job was queued.
- `dump` writes the arguments as they were given, in a file only its owner can read; see [secrets in arguments](/docs/how-to/add-worker#secrets-in-arguments).
- `import` does not look at the status of a job: completed and cancelled ones run again, and a delayed one starts at once. Dump with `--status queued` to leave the finished ones out. On Redis all of them go to the `default` queue.

In production the ones that change the queue [need `--write` and `LOCO_ACTOR`](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production). See the full flag list in the [CLI reference](/docs/reference/cli#23-jobs-subcommands).

### When a worker dies

A worker process that is killed (`SIGKILL`, out of memory, a lost server) leaves its running jobs in `processing`. The other workers put them back in the queue. There is nothing to configure; it works the same on all three backends.

Every worker process writes a heartbeat to the queue's own database once a minute. When a process has written none for 5 minutes it counts as dead, and its jobs go back to `queued`. The age of a job plays no part: a job may run for hours, also one that never yields, and is left alone as long as its process is alive. A worker that starts looks for dead processes too, so with a single worker the jobs come back at the first check after both the restart and the 5 minutes.

**A job can run twice.** A worker can die after a job did its work and before the queue recorded it, and a worker that was cut off from the database for longer than the threshold may still be running a job that another one has taken. Write jobs so that a second run does no harm: check whether the work is done, use `find_or_create_by` on a column with a unique index, or give the payment provider an idempotency key.

A job that kills its worker each time (one that runs out of memory, for example) is not tried forever. After 3 recoveries in a row the next death marks it `failed`, with an error that says so in `cargo loco jobs show <ID>`. An error returned by the job does not count here; for those see [retries](/docs/how-to/add-worker#retries).

The times can be changed under `queue.process`:

```yaml
queue:
  kind: Postgres
  uri: "<%= get_env(name='PGQ_URL', default='postgres://localhost:5432/mydb') %>"
  # ...
  process:
    heartbeat_interval_seconds: 60 # default 60
    alive_threshold_seconds: 300 # default 300; must be more than the interval
    max_recoveries: 3 # default 3
```

Heartbeats are written and compared with the clock of the queue's database (or Redis), so workers whose clocks differ do not take each other's jobs. The workers of a SQLite queue share one machine and its clock.

### Stopping a worker

On `SIGTERM` or ctrl-c a worker takes no more jobs and gives the running ones [`shutdown_timeout`](/docs/reference/configuration#shutdown_timeout) to finish, 25 seconds by default. It is a setting at the top level of the config, and in a process that also serves requests the same limit holds for both. Jobs still running then are stopped at their next `.await` and go back to the queue, for the next worker to run from the start. This does not count as a failure or as a recovery.

Your platform must wait a few seconds longer than that between `SIGTERM` and `SIGKILL`:

| Platform | Waits by default | Change it with |
|---|---|---|
| Kubernetes | 30 seconds | `terminationGracePeriodSeconds` |
| Docker | 10 seconds | `docker stop -t 30`, or `stop_grace_period: 30s` in Compose |
| systemd | 90 seconds | `TimeoutStopSec` |

On Docker, raise the wait or lower `shutdown_timeout` to about 5 seconds. Otherwise a long job is killed with its worker. It is recovered as above, about 5 minutes later, and that counts towards `max_recoveries`.

### Requeue by age (reaper)

Older than the recovery above, and rarely needed next to it. A `reaper` block has every running job write a heartbeat of its own, and requeues the jobs whose last one, or whose start, is older than the given age. It works the same on all three backends. Configure it for every worker process: a job of a worker without it writes no heartbeat.

```yaml
queue:
  kind: Postgres
  uri: "<%= get_env(name='PGQ_URL', default='postgres://localhost:5432/mydb') %>"
  # ...
  reaper:
    age_minutes: 10 # requeue jobs stuck in "processing" for longer than this
    interval_seconds: 60 # optional, default 60 — how often to sweep
```

It is off by default. The limit of `max_recoveries` holds for it as well.

### Automatic cleanup (retention)

The Postgres and SQLite queues keep finished jobs forever, so the table grows with every job. To have the running worker process delete them, opt in with a `retention` block. Each status is optional, and one you leave out is kept; `queued` and `processing` jobs are never deleted:

```yaml
queue:
  kind: Postgres
  uri: "<%= get_env(name='PGQ_URL', default='postgres://localhost:5432/mydb') %>"
  # ...
  retention:
    completed_days: 7 # delete completed jobs 7 days after they finished
    cancelled_days: 7
    failed_days: 30 # keep failures longer, you may want `jobs retry`
    interval_seconds: 3600 # optional, default 3600
```

Leaving `retention` unset (the default) deletes nothing on these two.

Redis holds the jobs in memory, so there finished jobs expire by default: completed and cancelled ones after a day, failed ones after 180 days. The same block changes that. `null` keeps the jobs of a status forever, and `0` deletes them as they finish:

```yaml
queue:
  kind: Redis
  uri: "<%= get_env(name='REDIS_URL', default='redis://localhost:6379') %>"
  # ...
  retention:
    completed_days: 7 # default 1
    cancelled_days: 1 # default 1
    failed_days: 30 # default 180
```

The expiry is set when a job finishes, so there is no sweep and no `interval_seconds`, and a change applies to the jobs that finish after it.

## Choosing between the three

- **Redis** — named queues, no extra schema. Good default if you already run Redis.
- **Postgres** — no extra moving part if your app's database is already Postgres; `FOR UPDATE SKIP LOCKED` lets many workers claim jobs at the same time.
- **SQLite** — zero extra infrastructure for small deployments or local dev; one connection writes at a time, so it's less suited to high worker concurrency.
