//! `PoolSettings`: the pool keys of a database configuration as typed values (unit ST, D1002).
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
    /// Longest a connection lives; `None` is forever (the default).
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
    /// Open `min_connections` while connecting (`preconnect: true`). Default false.
    pub preconnect: bool,
    /// Rails `pool_jitter`: each slot's durations (`max_age`, `keepalive`) are shortened by a share of up to this
    /// fraction, clamped to `0..=1`. Default 0.2.
    pub pool_jitter: f64,
}

fn bad(message: String) -> Error {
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

impl PoolSettings {
    /// Build from a configuration's raw pairs. `pool` is the legacy name of `max_connections`.
    ///
    /// # Errors
    /// `Error::Configuration` for a value that is not a number, for `pool` and
    /// `max_connections` set to different values, and for `pool` together with
    /// `min_connections` (Rails: "Ambiguous configuration").
    pub fn from_pairs(pairs: &[(&str, Option<&str>)]) -> Result<Self> {
        let get = |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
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
        let max_connections = match max.or(pool) {
            None => Some(5),
            Some(None) => None,
            Some(Some(text)) => match count("max_connections", text)? {
                n if n < 0 => None,
                n => Some(u32::try_from(n).map_err(|_| bad(format!("`{text}` is too large")))?),
            },
        };
        let min_connections = match get("min_connections").flatten() {
            None => 0,
            Some(text) => u32::try_from(count("min_connections", text)?.max(0)).unwrap_or(0),
        };
        let max_age = match get("max_age").flatten() {
            None => None,
            Some(text) => Some(duration(secs("max_age", text)?)),
        };
        let keepalive = match get("keepalive") {
            None | Some(None) => Some(Duration::from_secs(600)),
            Some(Some("false")) => None,
            Some(Some(text)) => {
                let v = secs("keepalive", text)?;
                (v > 0.0).then(|| duration(v))
            }
        };
        let checkout_timeout = match get("checkout_timeout").flatten() {
            None => Duration::from_secs(5),
            Some(text) => duration(secs("checkout_timeout", text)?),
        };
        let reaping_frequency = match get("reaping_frequency") {
            None => Some(Duration::from_secs(20)),
            Some(None) => None,
            Some(Some(text)) => Some(duration(secs("reaping_frequency", text)?)),
        };
        let idle_timeout = match get("idle_timeout") {
            None => Some(Duration::from_secs(300)),
            Some(None) => None,
            Some(Some(text)) => {
                let v = secs("idle_timeout", text)?;
                (v > 0.0).then(|| duration(v))
            }
        };
        // Rails `default_reaping_frequency`: `[20, idle_timeout, max_age, keepalive].compact.min`.
        let reaping_frequency = if get("reaping_frequency").is_none() {
            [reaping_frequency, idle_timeout, max_age, keepalive]
                .into_iter()
                .flatten()
                .min()
        } else {
            reaping_frequency
        };
        let threads = match get("max_threads").flatten() {
            None => None,
            Some(text) => u32::try_from(count("max_threads", text)?)
                .ok()
                .filter(|n| *n > 0),
        };
        let min_threads = match get("min_threads").flatten() {
            None => 0,
            Some(text) => u32::try_from(count("min_threads", text)?.max(0)).unwrap_or(0),
        };
        let preconnect = matches!(get("preconnect").flatten(), Some("true" | "1"));
        let pool_jitter = match get("pool_jitter").flatten() {
            None => 0.2,
            Some(text) => secs("pool_jitter", text)?.clamp(0.0, 1.0),
        };
        Ok(Self {
            preconnect,
            pool_jitter,
            threads,
            min_threads,
            max_connections,
            min_connections,
            max_age,
            keepalive,
            checkout_timeout,
            reaping_frequency,
            idle_timeout,
        })
    }

    /// Threads the pool is sized for: `max_threads` when set, else `max_connections`, or 5
    /// when that is unlimited.
    #[must_use]
    pub fn max_threads(&self) -> u32 {
        self.threads.or(self.max_connections).unwrap_or(5)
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
    pub fn apply(&self, options: ConnectOptions) -> ConnectOptions {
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
            .unlimited_connections(self.max_connections.is_none());
        options
    }
}
