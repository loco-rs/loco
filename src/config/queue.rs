use serde::{Deserialize, Serialize};

#[cfg(feature = "sqlite")]
use super::database::db_max_conn;
use super::database::{db_connect_timeout, db_idle_timeout, db_min_conn};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "kind")]
#[non_exhaustive]
pub enum QueueConfig {
    /// Redis queue
    Redis(RedisQueueConfig),
    /// Postgres queue (requires `postgres` feature)
    #[cfg(feature = "postgres")]
    Postgres(PostgresQueueConfig),
    /// Sqlite queue (requires `sqlite` feature)
    #[cfg(feature = "sqlite")]
    Sqlite(SqliteQueueConfig),
}

impl QueueConfig {
    /// Whether this queue is configured to discard all jobs on startup,
    /// whichever backend it uses.
    #[must_use]
    pub const fn dangerously_flush(&self) -> bool {
        match self {
            Self::Redis(config) => config.dangerously_flush,
            #[cfg(feature = "postgres")]
            Self::Postgres(config) => config.dangerously_flush,
            #[cfg(feature = "sqlite")]
            Self::Sqlite(config) => config.dangerously_flush,
        }
    }

    /// The URI of the database that holds the jobs, when one does.
    #[cfg(loco_db)]
    pub(crate) fn database_uri(&self) -> Option<&str> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres(config) => Some(&config.uri),
            #[cfg(feature = "sqlite")]
            Self::Sqlite(config) => Some(&config.uri),
            Self::Redis(_) => None,
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RedisQueueConfig {
    pub uri: String,
    #[serde(default)]
    pub dangerously_flush: bool,

    /// Custom queue names declaration. Useful to model priority queues.
    /// The first in the list is the most important one. The default queues come
    /// before all of them.
    pub queues: Option<Vec<String>>,

    #[serde(default = "num_workers")]
    pub num_workers: u32,

    /// Opt-in visibility-timeout reaper. See [`ReaperConfig`].
    #[serde(default)]
    pub reaper: Option<ReaperConfig>,

    /// How worker processes report that they are alive, how the jobs of a dead
    /// one are recovered, and how long a stopping worker waits for its jobs.
    #[serde(default)]
    pub process: WorkerProcessConfig,

    /// How long finished jobs are kept. See [`RedisRetentionConfig`].
    #[serde(default)]
    pub retention: RedisRetentionConfig,
}

/// The secrets do not show.
impl std::fmt::Debug for RedisQueueConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::credentials::masked_debug(f, "RedisQueueConfig", self)
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
#[allow(clippy::struct_excessive_bools)]
pub struct PostgresQueueConfig {
    pub uri: String,

    #[serde(default)]
    pub dangerously_flush: bool,

    #[serde(default)]
    pub enable_logging: bool,

    /// The most connections of the queue's own pool, on top of the ones of the database. Workers
    /// share them: one is in use only while a statement runs, not while a job does.
    #[serde(default = "pg_queue_max_conn")]
    pub max_connections: u32,

    #[serde(default = "db_min_conn")]
    pub min_connections: u32,

    #[serde(default = "db_connect_timeout")]
    pub connect_timeout: u64,

    #[serde(default = "db_idle_timeout")]
    pub idle_timeout: u64,

    #[serde(default = "pgq_poll_interval")]
    pub poll_interval_sec: u32,

    #[serde(default = "num_workers")]
    pub num_workers: u32,

    /// Opt-in visibility-timeout reaper. See [`ReaperConfig`].
    #[serde(default)]
    pub reaper: Option<ReaperConfig>,

    /// How worker processes report that they are alive, how the jobs of a dead
    /// one are recovered, and how long a stopping worker waits for its jobs.
    #[serde(default)]
    pub process: WorkerProcessConfig,

    /// Opt-in deletion of finished jobs. See [`RetentionConfig`].
    #[serde(default)]
    pub retention: Option<RetentionConfig>,

    /// Whether worker processes hear of jobs that other processes queue through `LISTEN` and
    /// `NOTIFY`, which costs each one a connection. They look every `poll_interval_sec` either way.
    #[serde(default = "enable_listen_notify")]
    pub enable_listen_notify: bool,

    /// The queue's `uri` goes through `PgBouncer` with `pool_mode = session`. See
    /// [`Database::session_pooler`](super::Database::session_pooler).
    #[serde(default)]
    pub session_pooler: bool,
}

/// The secrets do not show.
impl std::fmt::Debug for PostgresQueueConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::credentials::masked_debug(f, "PostgresQueueConfig", self)
    }
}

const fn pg_queue_max_conn() -> u32 {
    10
}

const fn enable_listen_notify() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg(feature = "sqlite")]
#[serde(deny_unknown_fields)]
pub struct SqliteQueueConfig {
    pub uri: String,

    #[serde(default)]
    pub dangerously_flush: bool,

    #[serde(default)]
    pub enable_logging: bool,

    #[serde(default = "db_max_conn")]
    pub max_connections: u32,

    #[serde(default = "db_min_conn")]
    pub min_connections: u32,

    #[serde(default = "db_connect_timeout")]
    pub connect_timeout: u64,

    #[serde(default = "db_idle_timeout")]
    pub idle_timeout: u64,

    #[serde(default = "sqlt_poll_interval")]
    pub poll_interval_sec: u32,

    #[serde(default = "num_workers")]
    pub num_workers: u32,

    /// Opt-in visibility-timeout reaper. See [`ReaperConfig`].
    #[serde(default)]
    pub reaper: Option<ReaperConfig>,

    /// How worker processes report that they are alive, how the jobs of a dead
    /// one are recovered, and how long a stopping worker waits for its jobs.
    #[serde(default)]
    pub process: WorkerProcessConfig,

    /// Opt-in deletion of finished jobs. See [`RetentionConfig`].
    #[serde(default)]
    pub retention: Option<RetentionConfig>,
    /// PRAGMAs merged over the production defaults on every queue connection.
    /// See [`SqliteConfig`](super::SqliteConfig).
    #[serde(default)]
    pub pragmas: std::collections::BTreeMap<String, String>,
}

/// Configuration for an opt-in visibility-timeout reaper.
///
/// When set on a queue config, the queue provider spawns a background task
/// that periodically requeues jobs stuck in `Processing` for longer than
/// `age_minutes` (for example, because the worker that dequeued them
/// crashed before completing or failing them). The age counts from when a
/// worker took the job, or from the last heartbeat that a running job writes
/// while this is set. It reuses the same requeue logic as `cargo loco jobs
/// requeue`.
///
/// This is entirely opt-in: leaving `reaper` unset (`None`, the default)
/// keeps existing behavior unchanged and no background task is spawned.
///
/// ```yaml
/// queue:
///   kind: Postgres
///   uri: "<%= get_env(name=\"LOCO_QUEUE_URL\", default=\"postgres://localhost:5432/loco_app\") %>"
///   # Optional: automatically requeue jobs stuck in `processing` (e.g. after a worker crash).
///   # reaper:
///   #   age_minutes: 10
///   #   interval_seconds: 60
/// ```
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReaperConfig {
    /// Requeue jobs that have been in the `processing` state for longer than
    /// this many minutes.
    pub age_minutes: i64,

    /// How often, in seconds, the reaper sweeps for stale jobs.
    #[serde(default = "default_reaper_interval_seconds")]
    pub interval_seconds: u64,
}

/// Configuration for opt-in retention of finished jobs.
///
/// The Postgres and `SQLite` queues keep every finished job. (The Redis queue does
/// not: see [`RedisRetentionConfig`].) When
/// `retention` is set, the queue provider spawns a background task that
/// periodically deletes jobs whose status is finished and whose
/// `updated_at` (the moment they finished) is older than the age set for
/// that status. A status left out is kept forever. `queued` and
/// `processing` jobs have no setting and are never deleted.
///
/// Off unless set, so upgrading never deletes anyone's jobs.
///
/// ```yaml
/// queue:
///   kind: Postgres
///   uri: "<%= get_env(name=\"LOCO_QUEUE_URL\", default=\"postgres://localhost:5432/loco_app\") %>"
///   # retention:
///   #   completed_days: 7
///   #   cancelled_days: 7
///   #   failed_days: 30
///   #   interval_seconds: 3600
/// ```
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RetentionConfig {
    /// Delete `completed` jobs this many days after they completed.
    #[serde(default)]
    pub completed_days: Option<i64>,

    /// Delete `cancelled` jobs this many days after they were cancelled.
    #[serde(default)]
    pub cancelled_days: Option<i64>,

    /// Delete `failed` jobs this many days after they failed.
    #[serde(default)]
    pub failed_days: Option<i64>,

    /// How often, in seconds, the sweep runs.
    #[serde(default = "default_retention_interval_seconds")]
    pub interval_seconds: u64,
}

impl RetentionConfig {
    /// The finished statuses that have an age set, with that age in days.
    #[must_use]
    pub fn ages(&self) -> Vec<(crate::bgworker::JobStatus, i64)> {
        use crate::bgworker::JobStatus;
        [
            (JobStatus::Completed, self.completed_days),
            (JobStatus::Cancelled, self.cancelled_days),
            (JobStatus::Failed, self.failed_days),
        ]
        .into_iter()
        .filter_map(|(status, days)| days.map(|d| (status, d)))
        .collect()
    }
}

/// How long the Redis queue keeps finished jobs.
///
/// Redis holds everything in memory, so unlike the SQL queues this one always has
/// a limit unless it is taken off: a status set to `null` is kept forever, and `0`
/// deletes its jobs as they finish. Each finished job has an expiry of its own, so a
/// change applies to the jobs that finish after it. `queued` and `processing` jobs
/// never expire.
///
/// ```yaml
/// queue:
///   kind: Redis
///   uri: "{{ get_env(name=\"LOCO_QUEUE_URL\", default=\"redis://localhost:6379\") }}"
///   # retention:
///   #   completed_days: 1
///   #   cancelled_days: 1
///   #   failed_days: 180
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RedisRetentionConfig {
    /// Delete `completed` jobs this many days after they completed, `1` by default,
    /// as Solid Queue does.
    pub completed_days: Option<u32>,

    /// Delete `cancelled` jobs this many days after they were cancelled, `1` by
    /// default.
    pub cancelled_days: Option<u32>,

    /// Delete `failed` jobs this many days after they failed, `180` by default, as
    /// Sidekiq does. Until then `jobs retry` can run them again.
    pub failed_days: Option<u32>,
}

impl RedisRetentionConfig {
    /// What is kept when the config does not say.
    pub const DEFAULT: Self = Self {
        completed_days: Some(1),
        cancelled_days: Some(1),
        failed_days: Some(180),
    };

    /// How many seconds a job that got `status` is kept; `None` for good.
    #[must_use]
    pub fn seconds(&self, status: &crate::bgworker::JobStatus) -> Option<u64> {
        use crate::bgworker::JobStatus;
        let days = match status {
            JobStatus::Completed => self.completed_days,
            JobStatus::Cancelled => self.cancelled_days,
            JobStatus::Failed => self.failed_days,
            JobStatus::Queued | JobStatus::Processing => None,
        };
        days.map(|days| u64::from(days) * 24 * 60 * 60)
    }
}

impl Default for RedisRetentionConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// How a worker process shows it is alive, and what happens to its jobs when it
/// dies or stops.
///
/// Every worker process keeps a heartbeat in the queue's own database. A process
/// whose heartbeat is older than `alive_threshold_seconds` counts as dead, and
/// another worker puts the jobs it was running back in the queue. The age of a
/// job plays no part, so a long job on a live worker is never taken over.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct WorkerProcessConfig {
    /// Seconds between two heartbeats, `60` by default. Each heartbeat also looks
    /// for dead processes and recovers their jobs.
    pub heartbeat_interval_seconds: u64,

    /// Seconds without a heartbeat after which a process counts as dead, `300` by
    /// default. Must be more than `heartbeat_interval_seconds`.
    pub alive_threshold_seconds: u64,

    /// How often in a row a job may be recovered from a dead worker, `3` by
    /// default. When the next worker dies running it too, the job is failed.
    pub max_recoveries: u32,
}

impl Default for WorkerProcessConfig {
    fn default() -> Self {
        Self {
            heartbeat_interval_seconds: 60,
            alive_threshold_seconds: 300,
            max_recoveries: 3,
        }
    }
}

fn default_retention_interval_seconds() -> u64 {
    3600
}

fn pgq_poll_interval() -> u32 {
    1
}

#[cfg(feature = "sqlite")]
fn sqlt_poll_interval() -> u32 {
    1
}

fn num_workers() -> u32 {
    2
}

fn default_reaper_interval_seconds() -> u64 {
    60
}
