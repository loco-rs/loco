//! Production defaults for `SQLite` connections.
//!
//! Most PRAGMAs (`synchronous`, `busy_timeout`, `foreign_keys`, `cache_size`,
//! `mmap_size`) belong to a *connection*, not to the database file, so running
//! them once after the pool is up leaves every other pooled connection on
//! `SQLite`'s defaults. They are therefore set on the connect options, which
//! sqlx applies to every connection it opens.
use std::collections::BTreeMap;

use sqlx::sqlite::SqliteConnectOptions;

/// The PRAGMAs Loco sets unless the config overrides them. Same values Rails 8
/// uses for `SQLite`.
pub const DEFAULTS: [(&str, &str); 7] = [
    ("journal_mode", "WAL"),
    ("synchronous", "NORMAL"),
    ("busy_timeout", "5000"),
    ("foreign_keys", "ON"),
    ("journal_size_limit", "67108864"),
    ("mmap_size", "134217728"),
    ("cache_size", "2000"),
];

fn is_in_memory(uri: &str) -> bool {
    uri.contains(":memory:") || uri.contains("mode=memory")
}

/// How long a connection may wait on a locked file while it opens.
///
/// Opening a connection runs the PRAGMAs, and some (`synchronous`,
/// `cache_size`, `journal_mode`) read the database file, so they wait on any
/// other connection's lock for up to `busy_timeout`. That wait happens inside
/// the pool's acquire timeout, so an acquire timeout shorter than
/// `busy_timeout` (500ms in the test configs) fails with `PoolTimedOut`
/// instead of waiting the lock out. Add this to the acquire timeout of every
/// `SQLite` pool.
pub fn open_budget_ms(overrides: &BTreeMap<String, String>) -> u64 {
    overrides
        .get("busy_timeout")
        .and_then(|v| v.parse().ok())
        .unwrap_or(5000)
}

/// Rejects PRAGMA names that are not plain identifiers.
///
/// # Errors
///
/// On the first invalid name, and on one set twice in different case.
pub fn validate(overrides: &BTreeMap<String, String>) -> crate::Result<()> {
    for name in overrides.keys() {
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(crate::Error::string(&format!(
                "invalid SQLite pragma name `{name}`"
            )));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    if let Some(twice) = overrides
        .keys()
        .find(|name| !seen.insert(name.to_lowercase()))
    {
        return Err(crate::Error::string(&format!(
            "the SQLite pragma `{twice}` is set twice, in different case"
        )));
    }
    Ok(())
}

/// Applies the defaults, then `overrides`, to `opts`. WAL is skipped for
/// in-memory databases, where it does nothing. Call [`validate`] first.
pub fn apply(
    mut opts: SqliteConnectOptions,
    uri: &str,
    overrides: &BTreeMap<String, String>,
) -> SqliteConnectOptions {
    let in_memory = is_in_memory(uri);
    for (name, value) in DEFAULTS {
        if in_memory && name == "journal_mode" {
            continue;
        }
        opts = opts.pragma(name, value);
    }
    for (name, value) in overrides {
        opts = opts.pragma(name.clone(), value.clone());
    }
    opts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pragma_set_twice_is_refused() {
        let set = |names: &[&str]| {
            validate(
                &names
                    .iter()
                    .map(|name| ((*name).to_string(), "1".to_string()))
                    .collect(),
            )
        };
        assert!(set(&["foreign_keys", "cache_size"]).is_ok());
        let err = set(&["foreign_keys", "FOREIGN_KEYS"]).unwrap_err();
        assert!(err.to_string().contains("twice"), "{err}");
    }
}
