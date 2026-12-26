# Corpus app: jobs — ORM-neutral specification

Unit M-O1b. Status: draft v1 (2026-12-02). Read with PLAN §5A.3. Expected values are never written here; they come from the recorded ActiveRecord run (AGENT-RULES rule 5).

## 0. Conventions

All shared rules (run model, clock, output encoding, closed error labels, ordering and NULL placement, id ranges, dialect type mapping, concurrency, `invariants.sql` format) are in [`../CONVENTIONS.md`](../CONVENTIONS.md); this spec cites them as "CONVENTIONS section N". Coverage ids are the ids of `maturity/taxonomy.toml`; the provisional ids earlier drafts used are mapped in [`../ID-MAP.md`](../ID-MAP.md).

App-specific additions: none beyond `NOW` (section 1), the anchor rows and shape table of section 5, and the **[D]** dialect notes in the sections that use them.


## 1. Domain

A database-backed background job system of the kind Rails apps run in production (GoodJob, Solid Queue, Que): producers enqueue jobs into named queues; worker processes claim ready jobs with row locks that skip rows other workers hold, run them, and record each attempt; failures retry with polynomial backoff until exhausted; jobs can be grouped into batches with a completion callback, chained parent → child, deduplicated by idempotency key, and enqueued on a schedule by recurring tasks. Three years of history are in the table, most of it finished work that is pruned in batches.

**What it stresses:** a queue table under `SKIP LOCKED` claim by 8 and 32 concurrent workers; status transitions guarded by optimistic locking; retries and backoff arithmetic on timestamps; counter columns kept in step with child rows inside transactions; unique-violation races (idempotency keys, recurring ticks); per-queue concurrency limits through a row lock on the parent; batched deletes over a large table; a self-referencing chain 50 deep; JSON arguments queried by path; `IN` lists above the bind limit.

`NOW` = `2026-03-01T12:00:00.000000Z`.

## 2. Schema

Seven tables. `PK` primary key, `FK` foreign key, `UQ` unique. Every `timestamp` is UTC (CONVENTIONS section 7).

### 2.1 `queues`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `name` | string(64) | no | | UQ `ux_queues_name` |
| `paused` | boolean | no | false | |
| `max_concurrency` | integer | yes | NULL | NULL = unlimited; `CHECK (max_concurrency IS NULL OR max_concurrency > 0)` |
| `created_at` | timestamp | no | | |
| `updated_at` | timestamp | no | | |

### 2.2 `jobs`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `queue_id` | bigint | no | | FK → `queues.id` ON DELETE RESTRICT |
| `job_class` | string(128) | no | | e.g. `Billing::ChargeInvoiceJob` |
| `args` | json | no | | always a JSON object |
| `result` | json | yes | NULL | SQL NULL until the job succeeds; JSON `null` when the job returned nothing |
| `priority` | smallint | no | 0 | lower value runs first; full smallint range allowed |
| `status` | string(16) | no | `'ready'` | `CHECK IN ('blocked','scheduled','ready','claimed','succeeded','failed','discarded','cancelled')` |
| `run_at` | timestamp | no | | earliest time the job may be claimed |
| `attempts` | integer | no | 0 | `CHECK (attempts >= 0)` |
| `max_attempts` | integer | no | 25 | `CHECK (max_attempts >= 1)` |
| `locked_by` | string(128) | yes | NULL | worker `name`; not a declared FK (workers are deleted while rows still name them) |
| `locked_at` | timestamp | yes | NULL | |
| `finished_at` | timestamp | yes | NULL | |
| `last_error` | text | yes | NULL | `"<ErrorClass>: <message>"` of the most recent failed attempt |
| `idempotency_key` | string(128) | yes | NULL | UQ with `queue_id` (`ux_jobs_idem`); many NULLs allowed on all dialects |
| `concurrency_key` | string(128) | yes | NULL | |
| `batch_id` | bigint | yes | NULL | FK → `batches.id` ON DELETE SET NULL |
| `parent_job_id` | bigint | yes | NULL | FK → `jobs.id` ON DELETE SET NULL; the job runs only after its parent succeeded |
| `legacy_queue_name` | string(64) | yes | NULL | deprecated (pre-`queues` era); set only on the oldest ~15% of rows, never read by new code |
| `lock_version` | integer | no | 0 | optimistic lock counter |
| `created_at` | timestamp | no | | |
| `updated_at` | timestamp | no | | |

Indexes: `ix_jobs_claim (queue_id, status, priority, run_at, id)`; `ix_jobs_finished (status, finished_at)`; `ix_jobs_batch (batch_id)`; `ix_jobs_parent (parent_job_id)`; `ix_jobs_concurrency (concurrency_key, status)`; `ix_jobs_locked_by (locked_by)`.
**[D]** A PostgreSQL partial index `WHERE status = 'ready'` would be the production choice; it is not used, to keep the schema as specified (D31: the original reason, MySQL has no partial indexes, no longer applies).

### 2.3 `job_executions`

One row per attempt.

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `job_id` | bigint | no | | FK → `jobs.id` ON DELETE CASCADE |
| `attempt` | integer | no | | 1-based; UQ with `job_id` (`ux_exec_attempt`) |
| `worker_name` | string(128) | no | | |
| `started_at` | timestamp | no | | |
| `finished_at` | timestamp | yes | NULL | NULL while running |
| `outcome` | string(16) | no | `'running'` | `CHECK IN ('running','ok','error','timeout')` |
| `error_class` | string(128) | yes | NULL | |
| `error_message` | text | yes | NULL | |
| `duration_ms` | integer | yes | NULL | `finished_at − started_at` in whole milliseconds, truncated |

Index: `ix_exec_worker (worker_name, outcome)`.

### 2.4 `batches`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `label` | string(128) | no | | not unique |
| `total_jobs` | integer | no | 0 | counter: jobs with this `batch_id` |
| `pending_jobs` | integer | no | 0 | counter: those not in a terminal status |
| `failed_jobs` | integer | no | 0 | counter: those in `failed` or `discarded` |
| `on_finish_class` | string(128) | yes | NULL | job class enqueued into queue `default` when `pending_jobs` reaches 0 |
| `finished_at` | timestamp | yes | NULL | |
| `created_at` | timestamp | no | | |
| `updated_at` | timestamp | no | | |

Terminal statuses: `succeeded`, `failed`, `discarded`, `cancelled`.

### 2.5 `workers`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `name` | string(128) | no | | UQ; `<hostname>:<pid>` in generated rows, short names for anchors |
| `hostname` | string(255) | no | | |
| `pid` | integer | no | | |
| `queues` | string(512) | no | | comma-separated queue names, e.g. `critical,default` (historical wart: not normalised) |
| `started_at` | timestamp | no | | |
| `last_heartbeat_at` | timestamp | no | | |

### 2.6 `recurring_tasks`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `key` | string(64) | no | | UQ. **`key` is a keyword.** |
| `job_class` | string(128) | no | | |
| `schedule` | string(64) | no | | 5-field cron text; steps never evaluate it (ticks are given as inputs) |
| `args` | json | no | | object |
| `queue_id` | bigint | no | | FK → `queues.id` ON DELETE RESTRICT |
| `enabled` | boolean | no | true | |
| `last_enqueued_at` | timestamp | yes | NULL | |
| `created_at` | timestamp | no | | |
| `updated_at` | timestamp | no | | |

### 2.7 `recurring_executions`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `recurring_task_id` | bigint | no | | FK → `recurring_tasks.id` ON DELETE CASCADE |
| `scheduled_at` | timestamp | no | | the tick; UQ with `recurring_task_id` (`ux_rec_tick`) — this is what makes two schedulers safe |
| `job_id` | bigint | yes | NULL | FK → `jobs.id` ON DELETE SET NULL (the job may be pruned) |
| `created_at` | timestamp | no | | |

## 3. Relations

- A queue has many jobs and many recurring tasks; a job and a recurring task each belong to one queue.
- A job has many executions (ordered by `attempt`); an execution belongs to one job.
- A batch has many jobs; a job optionally belongs to one batch.
- A job optionally has a parent job and has many child jobs (self-reference). Chains can be long (50 in the anchor data).
- A recurring task has many recurring executions; a recurring execution optionally points at the job it enqueued.
- A worker is linked to the jobs it holds only by `jobs.locked_by = workers.name` (no declared FK) and to its executions by `job_executions.worker_name = workers.name`.

## 4. Invariants

Each must hold at every quiescent point (seeded state and after every step). The SQL form is in `invariants.sql`; each query returns zero rows when the invariant holds.

| Id | Invariant |
|---|---|
| jobs.inv01 | A `claimed` job has `locked_by` and `locked_at` set; a job in any other status has both NULL. |
| jobs.inv02 | A job has `finished_at` set iff its status is terminal (`succeeded`, `failed`, `discarded`, `cancelled`). |
| jobs.inv03 | `0 ≤ attempts ≤ max_attempts`. |
| jobs.inv04 | A job's executions are numbered exactly `1..attempts` (count = attempts and max(attempt) = attempts; with `ux_exec_attempt` this forces 1..attempts). |
| jobs.inv05 | At most one `running` execution per job, and a job has one iff its status is `claimed`. |
| jobs.inv06 | A `succeeded` job's highest-numbered execution has outcome `ok`; a `failed` job's has outcome `error` or `timeout`. |
| jobs.inv07 | `result` is SQL NULL unless status is `succeeded`. |
| jobs.inv08 | For every batch: `total_jobs` = number of jobs with that `batch_id`; `pending_jobs` = those in a non-terminal status; `failed_jobs` = those in `failed` or `discarded`. |
| jobs.inv09 | A batch has `finished_at` set iff `total_jobs > 0` and `pending_jobs = 0`. |
| jobs.inv10 | A `blocked` job has a parent, and that parent is not `succeeded`. |
| jobs.inv11 | In a queue with `max_concurrency` set, the number of `claimed` jobs is at most `max_concurrency`. |
| jobs.inv12 | An execution with outcome `running` has `finished_at` and `duration_ms` NULL; any other outcome has both set. |
| jobs.inv13 | A recurring execution that points at a job points at one whose `job_class` equals the task's `job_class`. |
| jobs.inv14 | A `scheduled` or `ready` or `blocked` job has `locked_by` NULL and `finished_at` NULL (implied by J01/J02; kept as a cheap smoke check). |

## 5. Seed data (`gen.rs`)

`gen.rs(seed, scale, shape_set)` writes through raw SQL, never through the ORM under test. Integer keys are written explicitly, then sequences are reset (CONVENTIONS section 6). History spans `2023-03-01T00:00:00Z` to `NOW`.

### 5.1 Anchor rows (every seed, scale and shape set)

Queues (ids 1–9, in this order): `default`, `mailers`, `critical` (`max_concurrency` 2), `low`, `webhooks`, `reports`, `imports`, `maintenance` (`paused` true), `unused` (never has jobs or tasks).

Workers: `w-live-1` (queues `critical,default`, heartbeat `NOW − 10 s`), `w-live-2` (`default,low`, heartbeat `NOW − 20 s`), `w-dead` (`default`, heartbeat `NOW − 30 min`).

Anchor jobs are identified by `idempotency_key` (all `job_class` `Anchor::Job` unless stated, `args` `{"anchor":"<key>"}`, priority 0, `max_attempts` 25):

| Key | Queue | State |
|---|---|---|
| `anchor:ready-1` | default | ready, `run_at` NOW − 1 h, attempts 0, `lock_version` 0 |
| `anchor:ready-2` | default | ready, `run_at` NOW − 2 h, attempts 0, `lock_version` 3 |
| `anchor:claimed-live` | default | claimed by `w-live-1` at NOW − 40 s, attempts 1, running execution started NOW − 40 s; in batch `anchor-batch` |
| `anchor:claimed-retry` | default | claimed by `w-live-2` at NOW − 5 s, attempts 3 (executions 1–2 `error`, 3 running) |
| `anchor:claimed-last` | default | claimed by `w-live-2`, attempts 5, `max_attempts` 5 (1–4 `error`, 5 running) |
| `anchor:claimed-dead-1`, `anchor:claimed-dead-2` | default | claimed by `w-dead` at NOW − 31 min, attempts 1 and 2 |
| `anchor:retried-3` | mailers | succeeded at NOW − 1 d after 3 attempts (`error`, `error`, `ok`), `result` `{"delivered":true}` |
| `anchor:failed-1` | webhooks | failed at NOW − 2 d, attempts 25 of 25, `last_error` `Net::ReadTimeout: execution expired` |
| `anchor:null-result` | mailers | succeeded, `result` JSON `null` |
| `anchor:chain-1` … `anchor:chain-50` | low | `chain-k` has parent `chain-(k−1)`; chain-1 … chain-11 succeeded, chain-12 … chain-50 blocked |
| `dup:1` … `dup:100` | imports | ready |

`anchor-batch` (label `anchor-batch`, `on_finish_class` `Imports::FinalizeJob`): 10 jobs — 8 succeeded (`anchor:batch-ok-1` … `anchor:batch-ok-8`), 1 failed (`anchor:batch-failed`), and `anchor:claimed-live`; counters 10/1/1, not finished.
Batches labelled `nightly_2026-02-27`, `nightly_2026-02-28` (finished) and `nightlyX2026-02-28` (not finished): the last one matches `nightly_%` only if `_` is left unescaped.
The `critical` queue has 8 ready jobs (keys `anchor:crit-1` … `anchor:crit-8`, priorities 0…7) and no claimed jobs.
Recurring tasks: `hourly-sync` (queue `default`, `SyncJob`), `pulse-5m` (`webhooks`, `PulseJob`), `nightly-report` (`reports`, `ReportJob`), `disabled-task` (enabled false). `hourly-sync` has executions for every hour of `2026-02-28` and `2026-03-01` up to `11:00`; none at `12:00` or `13:00`.
Tenant jobs in `webhooks`: 5 ready jobs with `args.tenant_id` the JSON number 42, 1 ready job with `args.tenant_id` the JSON string `"42"`, 1 with `args.tenant_id` the JSON number `42.0`, which counts as equal to 42 (**unverified** that every dialect's JSON comparison agrees; if one does not, that is a finding to log, not a reason to drop the row).

### 5.2 Generated rows

| Table | Scale 1 | Scale 10 | Scale 100 | Distribution |
|---|---|---|---|---|
| `queues` | 9 | 9 | 9 | anchors only |
| `jobs` | 20,000 | 200,000 | 2,000,000 | queue Zipf(s = 1.1) over the 8 non-`unused` queues; status: succeeded 86%, failed 1.5%, discarded 0.5%, cancelled 0.5%, ready 5%, scheduled 6% (`run_at` uniform in (NOW, NOW + 7 d], 1% of them ≤ NOW to be promoted), claimed 0.3% (only by `w-live-*`, never above `max_concurrency`), blocked 0.2%; `created_at` uniform over history; 40 job classes with Zipf use; priority 0 (80%), −10 (10%), 10 (10%); 3% with `idempotency_key`, 5% with `concurrency_key` (12 distinct values) |
| `job_executions` | ≈ 23,000 | ≈ 230,000 | ≈ 2,300,000 | attempts per job: 1 (90%), 2–5 (9.5%), up to 25 (0.5%); `duration_ms` log-normal, median 180 |
| `batches` | 50 | 500 | 5,000 | 2–200 jobs each; 90% finished |
| `workers` | 6 | 12 | 24 | heartbeats within the last 60 s, plus the anchors |
| `recurring_tasks` | 12 | 12 | 12 | anchors + 8 more |
| `recurring_executions` | ≈ 2,000 | ≈ 20,000 | ≈ 200,000 | hourly/daily ticks; 20% have `job_id` NULL (job pruned) |

`legacy_queue_name` is set (to the queue's name) on jobs with `created_at` before `2023-08-01`, NULL elsewhere.

### 5.3 Shapes this app must include

| Shape | Table(s) | What `gen.rs` does |
|---|---|---|
| `S.rows.empty` | `workers`, `batches` | removes all non-anchor rows from both and every non-anchor job's `batch_id` |
| `S.rows.single` | `jobs` in queue `reports` | exactly one job in `reports` |
| `S.null.heavy` | `jobs` | `last_error`, `concurrency_key`, `idempotency_key`, `legacy_queue_name` NULL on 99% of generated rows (already near that; shape forces 100% on non-anchors except `legacy_queue_name`) |
| `S.sort.ties` | `jobs` | 500 ready jobs in `default` share `priority` 0 and one `run_at` (NOW − 10 min), so `id` is the only tie-breaker |
| `S.uni.normalization`, `S.uni.astral`, `S.uni.bidi_invisible` | `jobs.last_error`, `job_executions.error_message` | messages with NFC/NFD pairs, emoji, RTL text, zero-width joiners, combining marks, and strings longer than 200 code points whose 200th code point is astral |
| `S.str.empty_ws`, `S.str.quoting`, `S.str.like_meta`, `S.str.large_1mb` | `jobs.job_class`, `batches.label`, `jobs.last_error` | empty error message, whitespace-only, quotes, backslashes, `%` and `_`, a 1 MB `last_error` |
| `S.int.bounds` | `jobs.priority`, `jobs.max_attempts`, `jobs.id` | ready jobs with priorities −32768, −1, 0, 32767; one ready job with `max_attempts` 2147483647; on scale ≥ 10 the highest generated job id is 2^31 + 7 (ids above the 32-bit range) |
| `S.json.null`, `S.json.structure` | `jobs.args`, `jobs.result` | `result` JSON `null` vs SQL NULL, nesting depth 64, duplicate keys, integers 2^53+1 and 2^63−1, and the number `1e400` **[D]** (written on PG and SQLite only) |
| `S.in.empty`, `S.in.single`, `S.in.over_bind_limit` | — | no data change; steps J11 exercise it |
| `S.key.integer` | all | integer keys (the app's only key kind) |
| `S.rows.large_1e6` | `jobs`, `job_executions` | at scale 100: ≥ 10^6 rows each |
| `S.tree.self_ref_50` | `jobs.parent_job_id` | anchor chain of 50 |
| `S.time.precision` | `jobs.run_at`, `finished_at` | values with microseconds `.000001` and `.999999`, and `run_at` exactly NOW |

## 6. Workload steps

Shape notation: `{a, b}` an object with keys in that order; `[{…}]` a list. "Ready to claim" means status `ready`, `run_at ≤ NOW`, queue not paused.
**Claim order** within a set of queues: ascending `priority`, then `run_at`, then `id`. **Claim** of job *j* by worker *w*: status `claimed`, `locked_by` = *w*, `locked_at` = NOW, `attempts` + 1, `lock_version` + 1, `updated_at` NOW, and insert execution (`attempt` = new attempts, `worker_name` *w*, `started_at` NOW, outcome `running`). **Concurrency limit**: a claim in a queue with `max_concurrency` is allowed only if the queue's claimed count is below it; the check and the claim must be atomic (lock the queue row, then count). **Backoff** after the *n*-th failed attempt: `run_at` = NOW + (n⁴ + 15) seconds. **Terminal transition** of a job that has a batch: decrement `pending_jobs`; if the new status is `failed`/`discarded` increment `failed_jobs`; if `pending_jobs` becomes 0 set batch `finished_at` = NOW and, if `on_finish_class` is set, enqueue one job of that class into `default` with `args` `{"batch_id":<id>}`, `run_at` NOW. All in the same transaction as the transition.

### 6.1 Reads

**J01 `queue_overview`.** Inputs: none. Returns `[{queue, paused, ready, scheduled, claimed, blocked}]` for every queue (zero counts included), total order by `queue` (name). No state change.

**J02 `status_histogram`.** Returns `[{status, count}]` for statuses with at least one job, total order by `status`.

**J03 `peek_next`.** Inputs: queue `default`, limit 20. Returns the next 20 ready-to-claim jobs in claim order as `[{id, job_class, priority, run_at}]`, without locking. Total order = claim order.

**J04 `queue_latency`.** For each non-paused queue with at least one ready job whose `run_at ≤ NOW`: `latency_seconds` = floor((NOW − min(run_at)) in seconds). Returns `[{queue, latency_seconds}]`, total order by `queue`.

**J05 `failed_page`.** Failed jobs, page 3 with 25 per page (offset 50), total order by `finished_at` desc, `id` desc. Returns `{total, rows:[{id, job_class, attempts, finished_at, error_head}]}` where `total` is the count of failed jobs and `error_head` is the first 200 Unicode code points of `last_error` (not bytes, not graphemes; NULL stays null).

**J06 `job_detail`.** Inputs: key `anchor:retried-3` in queue `mailers`. Returns `{id, queue, job_class, status, attempts, result, executions:[{attempt, worker_name, outcome, error_class, duration_ms}]}`, executions in total order by `attempt`.

**J07 `batch_progress_literal_prefix`.** Batches whose `label` starts with the literal text `nightly_` (the `_` is not a wildcard). Returns `[{label, total_jobs, pending_jobs, failed_jobs, finished_at}]`, total order by `label`, `id`. The anchor `nightlyX2026-02-28` must not appear.

**J08 `stale_workers`.** Workers with `last_heartbeat_at < NOW − 5 min`. Returns `[{name, last_heartbeat_at}]`, total order by `name`.

**J09 `jobs_for_tenant`.** Ready or scheduled jobs in `webhooks` whose `args.tenant_id` is numerically equal to 42 as a JSON number (the string `"42"` does not match; `42.0` does). Returns `{count, ids}` with `ids` ascending. **[D]** Path syntax differs per dialect; PG `->>` alone would wrongly match `"42"`.

**J10 `class_failure_counts`.** For jobs with status `failed` and `job_class` starting with literal `Billing::`: `[{job_class, count}]`, total order by `job_class`.

**J11 `ids_in_lists`.** Three finds by `id IN (…)`: (a) empty list; (b) one element, the id of `anchor:ready-1`; (c) every multiple of 3 from 3 to 210,000 inclusive (70,000 values, above every dialect's bind limit). Returns `{empty:[…ids], one:[…ids], many_count, many_sum}`: ids ascending for (a) and (b); for (c) the count of matching jobs and the sum of their ids. **[D]** The list must be chunked or inlined; a driver error is a defect (PLAN §5A.4).

**J12 `chain_walk`.** From `anchor:chain-50` follow `parent_job_id` to the root. Returns the list of `idempotency_key`s from root to leaf (50 entries). A recursive query or 50 single-row reads are both acceptable.

**J13 `worker_load`.** For every worker, the number of `claimed` jobs whose `locked_by` equals its `name`. Returns `[{name, claimed}]`, total order by `name`; workers with 0 included.

**J14 `execution_stats_24h`.** For executions of jobs in queue `default` with `finished_at` in `[NOW − 24 h, NOW)`: per `job_class`, `{job_class, runs, errors, avg_ms}` where `errors` counts outcome `error` or `timeout` and `avg_ms` = floor(sum(duration_ms) / runs). Total order by `job_class`.

**J15 `recurring_due_at_tick`.** Inputs: tick `2026-03-01T12:00:00.000000Z`. Enabled recurring tasks with no execution at that tick. Returns the list of `key`s ascending.

**J16 `orphan_locks`.** `claimed` jobs whose `locked_by` names no row in `workers` (anti-join on a non-FK string column). Returns ids ascending.

### 6.2 Single-connection writes

**J17 `enqueue`.** Insert a job: queue `default`, `job_class` `Mailer::WelcomeJob`, `args` `{"user_id":7}`, priority 0, `run_at` NOW. Returns `{id, status, attempts, max_attempts, lock_version, created_at}` of the new row (id allowed by CONVENTIONS section 6) and the new count of ready jobs in `default`, as `{job:{…}, ready_in_default}`.

**J18 `enqueue_idempotent`.** Two enqueues into `default` with `idempotency_key`: first `anchor:ready-1` (exists: return it, insert nothing), then `fresh-key-1` (new). Returns `[{key, created, status}]` in input order. Implementation may use insert-on-conflict-do-nothing or check-then-insert; the output does not include the new id (CONVENTIONS section 6).

**J19 `enqueue_scheduled`.** Enqueue into `reports` with `run_at` NOW + 1 h. Returns `{status, run_at}` (`scheduled`, the timestamp).

**J20 `bulk_enqueue_batch`.** In one transaction: create batch `bulk-import-1` and insert 5,000 jobs into `imports`, `job_class` `Imports::RowJob`, `args` `{"row":i}` for i = 1…5000, priority `i mod 3`, `run_at` NOW, in that batch, using multi-row inserts (chunking allowed); set counters 5000/5000/0. Returns `{total_jobs, pending_jobs, by_priority:[{priority, count}]}`, `by_priority` total order by `priority`.

**J21 `bulk_enqueue_skip_duplicates`.** Insert jobs into `imports` with keys `dup:51` … `dup:250` (200 rows, `args` `{"n":k}`), skipping keys that already exist in that queue (seeded `dup:1` … `dup:100`). Returns `{inserted, skipped, total_dup}` where `total_dup` counts jobs in `imports` whose key starts with literal `dup:`.

**J22 `promote_scheduled`.** Move every `scheduled` job with `run_at ≤ NOW` to `ready`. Returns `{promoted}` (row count).

**J23 `unblock_children`.** Move every `blocked` job whose parent is `succeeded` to `ready` with `run_at` NOW. Returns `{count, anchor_keys}` where `anchor_keys` lists the moved jobs' keys starting with `anchor:` ascending (must be `["anchor:chain-12"]`).

**J24 `claim_one`.** Worker `w-live-1` claims one job from queues `critical`, `default` (the union, in claim order), honouring the concurrency limit. Returns `{id, queue, attempts, execution_attempt}`.

**J25 `claim_ten`.** Worker `w-live-2` claims up to 10 jobs from `default` in one statement or one transaction, in claim order. Returns the claimed ids in claim order.

**J26 `complete_batch_member`.** Complete `anchor:claimed-live` successfully with `result` `{"ok":true}`: status `succeeded`, `finished_at` NOW, `locked_by`/`locked_at` NULL, execution outcome `ok`, `finished_at` NOW, `duration_ms` = 40000; apply the terminal transition to `anchor-batch`, which finishes it and enqueues `Imports::FinalizeJob`. One transaction. Returns `{status, result, batch:{pending_jobs, failed_jobs, finished_at}, finalize_jobs}` where `finalize_jobs` is the count of `Imports::FinalizeJob` jobs whose `args.batch_id` is the batch id.

**J27 `fail_with_retry`.** Attempt 3 of `anchor:claimed-retry` raises `Net::ReadTimeout` with message `timed out after 30s`: execution `error` (class, message, `finished_at` NOW, `duration_ms` 5000); job `scheduled`, `run_at` = NOW + 96 s, `last_error` `Net::ReadTimeout: timed out after 30s`, lock cleared. Returns `{status, run_at, attempts, last_error}`.

**J28 `fail_exhausted`.** Attempt 5 of `anchor:claimed-last` raises `RuntimeError` / `boom`: attempts equal `max_attempts`, so the job becomes `failed` with `finished_at` NOW. Returns `{status, finished_at, attempts}`.

**J29 `discard_old_failed`.** In queue `webhooks`, set every `failed` job with `finished_at < NOW − 30 d` to `discarded` (batch counters unchanged: both statuses count as failed and terminal). Returns `{discarded}`.

**J30 `retry_failed`.** Operator retries `anchor:failed-1`: status `ready`, `run_at` NOW, `finished_at` NULL, `max_attempts` = attempts + 1, `last_error` kept, `lock_version` + 1. Returns `{status, attempts, max_attempts, last_error, lock_version}`.

**J31 `cancel_optimistic`.** Cancel `anchor:ready-1` expecting `lock_version` 0 (succeeds; status `cancelled`, `finished_at` NOW, `lock_version` 1), then cancel `anchor:ready-2` expecting `lock_version` 2 (actual 3: fails). Returns `[{key, outcome}]` with outcome `"cancelled"` or the error object `{"error":"stale"}`.

**J32 `reap_dead_workers`.** For each worker with heartbeat older than NOW − 5 min, in one transaction per worker: each job it holds goes back to `ready` with `run_at` NOW and lock cleared (attempts unchanged, since the attempt happened); its `running` execution becomes `timeout` with `finished_at` NOW and `duration_ms` = elapsed since `started_at`; then delete the worker. A held job whose attempts already equal `max_attempts` becomes `failed` instead. Returns `{released, failed, workers_deleted:[…names ascending]}`.

**J33 `prune_succeeded`.** Delete `succeeded` jobs with `finished_at < NOW − 90 d` and `batch_id` NULL, in chunks of 1,000 by ascending `id`, one transaction per chunk; executions go by cascade; recurring executions keep their row with `job_id` NULL. Returns `{deleted, chunks, remaining_succeeded}` where `chunks` = ceil(deleted / 1000).

**J34 `pause_blocks_claim`.** Pause `low`, then worker `w-live-2` tries to claim one job from `low`. Returns `{paused, claimed}` where `claimed` is `null`.

**J35 `recurring_enqueue`.** Tick `2026-03-01T12:00:00.000000Z`, due keys `hourly-sync`, `pulse-5m` (input). For each, in its own transaction: insert the recurring execution, enqueue a job of the task's class into its queue with the task's `args` and `run_at` = tick, link them, set `last_enqueued_at` = tick. Returns `[{key, job_class, queue, run_at}]` in input order.

**J36 `delete_queue_restrict`.** Delete queue `reports` (has jobs: `{"error":"foreign_key_violation"}`), then `unused` (succeeds). Returns `[{queue, outcome}]` with outcome `"deleted"` or the error object.

**J37 `savepoint_completion_batch`.** In one transaction, complete three claimed jobs (`anchor:claimed-dead-1`, `anchor:claimed-live`, `anchor:claimed-dead-2`), each inside its own savepoint. The second one's work deliberately inserts a duplicate execution `(job_id, attempt)` and fails with `unique_violation`; its savepoint is rolled back and the loop continues. Returns `[{key, outcome, status}]` in input order (`status` read after commit). The batch transition for `anchor:claimed-live` must also be rolled back.

### 6.3 Concurrency and failure

**J38 `drain_8_workers`** (C: 8 tasks). Setup: create queue `drain` and insert 2,000 ready jobs (`args` `{"n":i}`). Then 8 tasks loop: claim one ready job in `drain` with lock-skipping, mark it `succeeded` with an `ok` execution, commit; stop when nothing is claimable. Returns `{succeeded, executions, max_executions_per_job, still_ready}`, counts over `drain`. A correct implementation yields 2000, 2000, 1, 0; the recorded ActiveRecord run is still the reference (rule 5). **[D]** SQLite has no `SKIP LOCKED`: claims serialize through the single writer (`BEGIN IMMEDIATE` + busy timeout); the output must be the same.

**J39 `drain_32_workers_batched`** (C: 32). As J38 with 32 tasks each claiming 5 jobs per transaction. Same output shape.

**J40 `concurrency_limit_race`** (C: 8). 8 tasks each try to claim one job from `critical` (limit 2, 8 ready, 0 claimed), hold their transaction open at a barrier after claiming, then commit. Returns `{claimed, ready}` for `critical` after all tasks finish (2 and 6 by design). A task that cannot claim returns normally (no error).

**J41 `recurring_two_schedulers`** (C: 2, E: unique-violation race). Two tasks enqueue tick `2026-03-01T13:00:00.000000Z` for `hourly-sync`, both passing a barrier after checking that no execution exists and before inserting. Exactly one insert succeeds; the loser's `unique_violation` is caught and its transaction rolled back (no orphan job). Returns `{outcomes, executions, jobs}`: `outcomes` the sorted multiset `["created","duplicate"]`, `executions` and `jobs` the counts for that tick/class at that `run_at`.

**J42 `idempotency_race`** (C: 8, E: unique-violation race). 8 tasks enqueue into `default` with key `race:1`. Returns `{outcomes, rows}`: outcomes sorted (`created` once, `existing` seven times), rows = jobs with that key.

**J43 `crash_mid_claim`** (E: connection dropped mid-transaction). A task begins a transaction, claims `anchor:ready-1` (job row updated, execution inserted), then its connection is dropped before commit. A second connection then reads the job. Returns `{status, attempts, executions, pool_ok}` — `pool_ok` is true if a fresh query on the pool succeeds afterwards. **[D]** n/a on SQLite for the network cut; on SQLite the transaction is abandoned by closing the connection.

**J44 `lock_timeout_vs_skip`** (C: 2, E: lock wait timeout). Task A locks `anchor:ready-1` for update and waits at a barrier. Task B, with a 200 ms lock timeout: (1) tries to update that row (non-skipping) and gets `lock_timeout`; (2) claims one job from `default` with lock-skipping and gets a different job. Then A rolls back. Returns `{b_update, b_skip_claimed_other}`: the error object, and a boolean. **[D]** n/a on SQLite (no row locks; the whole database is the lock unit).

## 7. Coverage summary

| Axis | Values exercised (step ids) |
|---|---|
| S | `S.rows.empty` (J08, J13 under the shape), `S.rows.single` (J01), `S.null.heavy` (J05, J16), `S.sort.ties` (J03, J24, J25), `S.uni.normalization`, `S.uni.astral`, `S.uni.bidi_invisible` (J05), `S.str.empty_ws`, `S.str.quoting`, `S.str.like_meta`, `S.str.large_1mb` (J05, J07, J10), `S.int.bounds` (J03, J11), `S.time.precision` (J04, J22), `S.json.null`, `S.json.structure` (J06, J09), `S.in.empty`, `S.in.single`, `S.in.over_bind_limit` (J11), `S.key.integer` (all), `S.rows.large_1e6` (J02, J11, J33 at scale 100), `S.tree.self_ref_50` (J12) |
| C | pool (reads), transaction (J20, J26, J32, J33, J35), savepoint depth 1 (J37), concurrent 2 (J41, J44), concurrent 8 (J38, J40, J42), concurrent 32 (J39) |
| E | none; unique-violation race (J41, J42); connection dropped mid-transaction (J43); lock wait timeout (J44) |
