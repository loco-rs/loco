//! `PoolSettings`: the pool keys of a database configuration as typed values.
//!
//! Rails' `HashConfig` reads strings and symbols out of a hash, with `nil`, `false`, `0` and
//! `-1` each meaning something per key. Here the settings are a struct built from the raw
//! `(key, value)` pairs of a config file; a pair whose value is `None` is an explicit `nil`,
//! a key that is absent takes its default. `apply` copies them onto `ConnectOptions`.

use std::time::Duration;

use crate::error::{Error, Result};
use crate::exec::ConnectOptions;

/// Pool settings with Rails' defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct PoolSettings {
    /// Most connections; `None` is unlimited (`nil` or `-1`). Default 5.
    pub max_connections: Option<u32>,
    /// Connections kept open. Default 0.
    pub min_connections: u32,
    /// Longest a connection lives; `None` is forever (the default, and `0` or less).
    pub max_age: Option<Duration>,
    /// Idle time after which a connection is validated; `None` disables (`false` or `0`).
    /// Default 600 s.
    pub keepalive: Option<Duration>,
    /// How long a checkout waits. Default 5 s.
    pub checkout_timeout: Duration,
    /// How often idle connections are looked at. Default 20 s, lowered to `keepalive`.
    pub reaping_frequency: Option<Duration>,
    /// Idle time after which a connection is closed; `None` when `<= 0`. Default 300 s.
    pub idle_timeout: Option<Duration>,
    /// Threads the pool is sized for, when set with `max_threads`; see [`PoolSettings::max_threads`].
    pub threads: Option<u32>,
    /// Least threads (`min_threads`). Default 0.
    pub min_threads: u32,
    /// `max_threads: 0`: the pool's asynchronous queries run in the foreground
    /// ([`ConnectOptions::async_queries`]).
    pub threads_disabled: bool,
    /// Open `min_connections` while connecting (`preconnect: true`). Default false.
    pub preconnect: bool,
    /// Rails `pool_jitter`: each slot's durations (`max_age`, `keepalive`) are shortened by a share of up to this
    /// fraction, clamped to `0..=1`. Default 0.2.
    pub pool_jitter: f64,
}

const fn bad(message: String) -> Error {
    Error::Configuration(message)
}

fn secs(key: &str, text: &str) -> Result<f64> {
    text.trim()
        .parse::<f64>()
        .map_err(|_| bad(format!("`{key}: {text}` is not a number")))
}

fn count(key: &str, text: &str) -> Result<i64> {
    text.trim()
        .parse::<i64>()
        .map_err(|_| bad(format!("`{key}: {text}` is not a whole number")))
}

fn duration(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds.max(0.0))
}

/// A count setting where a negative number reads as zero (`min_connections`, `min_threads`); unset is zero.
fn non_negative<'a>(get: &impl Fn(&str) -> Option<Option<&'a str>>, key: &str) -> Result<u32> {
    Ok(match get(key).flatten() {
        None => 0,
        Some(text) => u32::try_from(count(key, text)?.max(0)).unwrap_or(0),
    })
}

/// `pool_jitter`: the share of `max_age` a slot's age may be off by, between 0 and 1; 0.2 when unset.
fn pool_jitter_of<'a>(get: &impl Fn(&str) -> Option<Option<&'a str>>) -> Result<f64> {
    Ok(match get("pool_jitter").flatten() {
        None => 0.2,
        Some(text) => secs("pool_jitter", text)?.clamp(0.0, 1.0),
    })
}

/// `keepalive`: 600 s when unset, `false` or zero for none.
fn keepalive_of<'a>(get: &impl Fn(&str) -> Option<Option<&'a str>>) -> Result<Option<Duration>> {
    match get("keepalive") {
        None | Some(None | Some("true")) => Ok(Some(Duration::from_secs(600))),
        Some(Some("false")) => Ok(None),
        Some(Some(text)) => positive("keepalive", text),
    }
}

/// `idle_timeout`: 300 s when unset, a blank value or zero for none.
fn idle_timeout_of<'a>(get: &impl Fn(&str) -> Option<Option<&'a str>>) -> Result<Option<Duration>> {
    match get("idle_timeout") {
        None => Ok(Some(Duration::from_secs(300))),
        Some(None) => Ok(None),
        Some(Some(text)) => positive("idle_timeout", text),
    }
}

/// A setting that reads a number of seconds, where zero or less means "off".
fn positive(key: &str, text: &str) -> Result<Option<Duration>> {
    let v = secs(key, text)?;
    Ok((v > 0.0).then(|| duration(v)))
}

/// `max_connections` (or its legacy name `pool`): `None` is unlimited; the two names set to different values, or
/// `pool` beside `min_connections`, are Rails' "Ambiguous configuration".
fn max_connections_of<'a>(get: &impl Fn(&str) -> Option<Option<&'a str>>) -> Result<Option<u32>> {
    let pool = get("pool");
    let max = get("max_connections");
    if let (Some(Some(p)), Some(Some(m))) = (pool, max)
        && count("pool", p)? != count("max_connections", m)?
    {
        return Err(bad(format!(
            "Ambiguous configuration: 'pool' ({p}) and 'max_connections' ({m}) are set to different values. Prefer just 'max_connections'."
        )));
    }
    if pool.is_some() && get("min_connections").is_some() {
        return Err(bad(
            "Ambiguous configuration: when setting 'min_connections', use 'max_connections' instead of 'pool'.".into(),
        ));
    }
    Ok(match max.or(pool) {
        None => Some(5),
        Some(None) => None,
        Some(Some(text)) => match count("max_connections", text)? {
            n if n < 0 => None,
            n => Some(u32::try_from(n).map_err(|_| bad(format!("`{text}` is too large")))?),
        },
    })
}

/// `reaping_frequency`, or Rails' `default_reaping_frequency` when it is not set:
/// `[20, idle_timeout, max_age, keepalive].compact.min`. `others` are `idle_timeout`, `max_age` and `keepalive`.
fn reaping_frequency_of<'a>(
    get: &impl Fn(&str) -> Option<Option<&'a str>>,
    others: [Option<Duration>; 3],
) -> Result<Option<Duration>> {
    let set = match get("reaping_frequency") {
        None => Some(Duration::from_secs(20)),
        Some(None) => None,
        Some(Some(text)) => Some(duration(secs("reaping_frequency", text)?)),
    };
    if get("reaping_frequency").is_none() {
        Ok([set, others[0], others[1], others[2]]
            .into_iter()
            .flatten()
            .min())
    } else {
        Ok(set)
    }
}

/// `max_threads`: the thread count (`None` when unset or zero) and whether zero turned the pool's threads off.
fn threads_of<'a>(get: &impl Fn(&str) -> Option<Option<&'a str>>) -> Result<(Option<u32>, bool)> {
    let Some(text) = get("max_threads").flatten() else {
        return Ok((None, false));
    };
    let n = count("max_threads", text)?;
    Ok((u32::try_from(n).ok().filter(|n| *n > 0), n == 0))
}

impl PoolSettings {
    /// Build from a configuration's raw pairs. `pool` is the legacy name of `max_connections`.
    ///
    /// # Errors
    /// `Error::Configuration` for a value that is not a number, for `pool` and
    /// `max_connections` set to different values, and for `pool` together with
    /// `min_connections` (Rails: "Ambiguous configuration").
    pub fn from_pairs(pairs: &[(&str, Option<&str>)]) -> Result<Self> {
        let get = |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
        let max_connections = max_connections_of(&get)?;
        let min_connections = non_negative(&get, "min_connections")?;
        let max_age = match get("max_age").flatten() {
            None => None,
            Some(text) => positive("max_age", text)?,
        };
        let keepalive = keepalive_of(&get)?;
        let checkout_timeout = match get("checkout_timeout").flatten() {
            None => Duration::from_secs(5),
            Some(text) => duration(secs("checkout_timeout", text)?),
        };
        let idle_timeout = idle_timeout_of(&get)?;
        let reaping_frequency = reaping_frequency_of(&get, [idle_timeout, max_age, keepalive])?;
        let (threads, threads_disabled) = threads_of(&get)?;
        let min_threads = non_negative(&get, "min_threads")?;
        let preconnect = matches!(get("preconnect").flatten(), Some("true" | "1"));
        let pool_jitter = pool_jitter_of(&get)?;
        Ok(Self {
            max_connections,
            min_connections,
            max_age,
            keepalive,
            checkout_timeout,
            reaping_frequency,
            idle_timeout,
            threads,
            min_threads,
            threads_disabled,
            preconnect,
            pool_jitter,
        })
    }

    /// Threads the pool is sized for: `max_threads` when set, else `max_connections`, but no more than 5
    /// (nor when that is unlimited).
    #[must_use]
    pub fn max_threads(&self) -> u32 {
        if self.threads_disabled {
            return 0;
        }
        self.threads
            .unwrap_or_else(|| self.max_connections.unwrap_or(5).min(5))
    }

    /// Callers allowed to wait for a connection: four per thread.
    #[must_use]
    pub fn max_queue(&self) -> u32 {
        self.max_threads() * 4
    }

    /// Copy the settings onto `options`. An unlimited `max_connections` leaves the options'
    /// own limit (unless `unlimited`); `keepalive`, `reaping_frequency` and `pool_jitter` go to the pool's slots (the
    /// reaper pings slots silent longer than `keepalive` each `reaping_frequency`).
    #[must_use]
    pub const fn apply(&self, options: ConnectOptions) -> ConnectOptions {
        let mut options = options
            .min_connections(self.min_connections)
            .acquire_timeout(self.checkout_timeout)
            .idle_timeout(self.idle_timeout)
            .max_lifetime(self.max_age)
            .preconnect(self.preconnect);
        if let Some(max) = self.max_connections {
            options = options.max_connections(max);
        }
        options = options
            .slot_keepalive(self.keepalive)
            .reaping_frequency(self.reaping_frequency)
            .max_age_jitter(self.pool_jitter)
            .unlimited_connections(self.max_connections.is_none())
            .async_queries(!self.threads_disabled);
        options
    }
}

/// Rails `ActiveRecord.async_query_executor`: what runs a pool's asynchronous queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsyncQueryExecutor {
    /// `nil`: no executor; an asynchronous query runs in the foreground.
    Null,
    /// `:global_thread_pool`: one executor shared by every pool.
    GlobalThreadPool,
    /// `:multi_thread_pool`: an executor for each pool that enables it (`max_threads > 0`).
    MultiThreadPool,
}

/// What an executor does with a query it has no room for (Rails `fallback_policy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallbackPolicy {
    /// The caller runs the query itself.
    CallerRuns,
}

/// A thread pool executor's configuration (Rails `Concurrent::ThreadPoolExecutor`): two executors are the same
/// executor when [`id`](Self::id) is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadPool {
    /// The least number of threads kept.
    pub min_length: u32,
    /// The most threads the executor runs.
    pub max_length: u32,
    /// How many tasks may wait for a thread.
    pub max_queue: u32,
    /// What happens to a task when the queue is full.
    pub fallback_policy: FallbackPolicy,
    /// The executor's identity.
    pub id: u64,
}

/// The async query executor setting and the global executor, as one value (Rails keeps them on `ActiveRecord`).
#[derive(Clone, Debug)]
pub struct AsyncExecutors {
    kind: AsyncQueryExecutor,
    concurrency: Option<u32>,
    global_id: u64,
    next: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl AsyncExecutors {
    /// The setting `kind`, with the default global concurrency (4).
    #[must_use]
    pub fn new(kind: AsyncQueryExecutor) -> Self {
        static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let base = IDS.fetch_add(1 << 20, std::sync::atomic::Ordering::Relaxed);
        Self {
            kind,
            concurrency: None,
            global_id: base,
            next: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(base + 1)),
        }
    }

    /// Rails `ActiveRecord.async_query_executor`: the setting.
    #[must_use]
    pub const fn kind(&self) -> AsyncQueryExecutor {
        self.kind
    }

    /// Rails `ActiveRecord.global_executor_concurrency = n`.
    ///
    /// # Errors
    /// `Error::Configuration` (Rails `ArgumentError`) unless the executor is the global thread pool.
    pub fn set_global_concurrency(&mut self, n: u32) -> Result<()> {
        if self.kind != AsyncQueryExecutor::GlobalThreadPool {
            return Err(bad("`global_executor_concurrency` cannot be set when the executor is nil or set to `:multi_thread_pool`. For multiple thread pools, please set the concurrency in your database configuration.".to_owned()));
        }
        self.concurrency = Some(n);
        Ok(())
    }

    /// The executor a pool with these settings gets (Rails `ConnectionPool#build_async_executor`): `None` under the
    /// null executor and for a multi-thread pool whose configuration does not enable it.
    #[must_use]
    pub fn executor_for(&self, settings: &PoolSettings) -> Option<ThreadPool> {
        match self.kind {
            AsyncQueryExecutor::Null => None,
            AsyncQueryExecutor::GlobalThreadPool => {
                let n = self.concurrency.unwrap_or(4);
                Some(ThreadPool {
                    min_length: 0,
                    max_length: n,
                    max_queue: n * 4,
                    fallback_policy: FallbackPolicy::CallerRuns,
                    id: self.global_id,
                })
            }
            AsyncQueryExecutor::MultiThreadPool => {
                if settings.threads_disabled {
                    return None;
                }
                Some(ThreadPool {
                    min_length: settings.min_threads,
                    max_length: settings.max_threads(),
                    max_queue: settings.max_queue(),
                    fallback_policy: FallbackPolicy::CallerRuns,
                    id: self.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                })
            }
        }
    }
}
