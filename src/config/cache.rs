use serde::{Deserialize, Serialize};

/// Cache configurations for the application
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(tag = "kind")]
#[non_exhaustive]
pub enum CacheConfig {
    /// In-memory cache
    InMem(InMemCacheConfig),
    #[cfg(feature = "redis")]
    /// Redis cache
    Redis(RedisCacheConfig),
    #[cfg(loco_db)]
    /// Cache stored in the application database (Postgres or `SQLite`)
    Database(DatabaseCacheConfig),
    /// Null cache
    #[default]
    Null,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InMemCacheConfig {
    #[serde(default = "cache_in_mem_max_capacity")]
    pub max_capacity: u64,
}

fn cache_in_mem_max_capacity() -> u64 {
    32 * 1024 * 1024
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RedisCacheConfig {
    pub uri: String,
    /// Sets the maximum number of connections managed by the pool.
    pub max_size: u32,
}

/// The secrets do not show.
impl std::fmt::Debug for RedisCacheConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::credentials::masked_debug(f, "RedisCacheConfig", self)
    }
}

/// Settings of the database cache (`cache.kind: Database`). Both fields have
/// defaults, so `kind: Database` alone is a complete configuration.
#[cfg(loco_db)]
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DatabaseCacheConfig {
    /// Sweep expired rows after this many writes. `0` turns the sweep off.
    #[serde(default = "cache_db_sweep_every")]
    pub sweep_every: u64,
    /// The most expired rows one sweep deletes.
    #[serde(default = "cache_db_sweep_batch")]
    pub sweep_batch: u64,
}

#[cfg(loco_db)]
impl Default for DatabaseCacheConfig {
    fn default() -> Self {
        Self {
            sweep_every: cache_db_sweep_every(),
            sweep_batch: cache_db_sweep_batch(),
        }
    }
}

#[cfg(loco_db)]
fn cache_db_sweep_every() -> u64 {
    100
}

#[cfg(loco_db)]
fn cache_db_sweep_batch() -> u64 {
    1000
}

#[cfg(all(test, loco_db))]
mod tests {
    use super::*;

    #[test]
    fn database_cache_needs_nothing_but_its_kind() {
        let CacheConfig::Database(cfg) = serde_yaml::from_str("kind: Database").unwrap() else {
            panic!("expected the Database kind");
        };
        assert_eq!((cfg.sweep_every, cfg.sweep_batch), (100, 1000));

        let CacheConfig::Database(cfg) =
            serde_yaml::from_str("kind: Database\nsweep_every: 5\nsweep_batch: 7").unwrap()
        else {
            panic!("expected the Database kind");
        };
        assert_eq!((cfg.sweep_every, cfg.sweep_batch), (5, 7));
    }
}
