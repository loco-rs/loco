use serde::{Deserialize, Serialize};

/// Database configuration
///
/// Configures the loco-orm connection and pool, as well as Loco's additional DB
/// management utils such as `auto_migrate`, `truncate` and `recreate`.
///
/// Example (development):
/// ```yaml
/// # config/development.yaml
/// database:
///   uri: <%= get_env(name="DATABASE_URL", default="...") %>
///   # replica_uri: <%= get_env(name="DATABASE_REPLICA_URL", default="...") %>
///   enable_logging: true
///   connect_timeout: 5000
///   idle_timeout: 300000
///   min_connections: 1
///   max_connections: 1
///   auto_migrate: true
///   dangerously_truncate: false
///   dangerously_recreate: false
/// ```
#[derive(Clone, Deserialize, Serialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct Database {
    /// The URI for connecting to the database. For example:
    /// * Postgres: `postgres://root:12341234@localhost:5432/myapp_development`
    /// * Sqlite: `sqlite://db.sqlite?mode=rwc`
    pub uri: String,

    /// A read replica (same dialect as `uri`), with a pool of its own: reads through
    /// `db.replica()` or `db.connected_to(Role::Reading)` go there, like Rails'
    /// `connects_to database: { reading: .. }`. Leave it out and reads go to `uri`.
    #[serde(default)]
    pub replica_uri: Option<String>,

    /// Enable `SQLx` statement logging
    pub enable_logging: bool,

    /// Minimum number of connections for a pool
    pub min_connections: u32,

    /// Maximum number of connections for a pool
    pub max_connections: u32,

    /// How long to wait for a connection, in milliseconds. New apps use 5000, like Rails'
    /// `checkout_timeout`. `acquire_timeout` wins when both are set.
    pub connect_timeout: u64,

    /// Set the idle duration before closing a connection
    pub idle_timeout: u64,

    /// The same wait as `connect_timeout`, and used in its place when set.
    pub acquire_timeout: Option<u64>,

    /// `PostgreSQL` only: how long to wait for the answer to one statement, in
    /// milliseconds, before the connection is given up. The server ends a slow
    /// statement by itself (`statement_timeout`); this is for a server or a
    /// network that says nothing. Migrations count too.
    pub client_timeout: Option<u64>,

    /// PostgreSQL behind `PgBouncer` with `pool_mode = session`. Loco refuses to
    /// connect through a pooler that does not track prepared statements, as one
    /// in session mode, unless this says that it is one. Never set it for
    /// transaction mode: a query could get the rows of another client.
    #[serde(default)]
    pub session_pooler: bool,

    /// Run migration up when application loads. It is recommended to turn it on
    /// in development. In production keep it off, and explicitly migrate your
    /// database every time you need.
    #[serde(default)]
    pub auto_migrate: bool,

    /// Truncate database when application loads. It will delete data from your
    /// tables. Commonly used in `test`.
    #[serde(default)]
    pub dangerously_truncate: bool,

    /// Recreate schema when application loads. Use it when you want to reset
    /// your database *and* structure (drop), this also deletes all of the data.
    /// Useful when you're just sketching out your project and trying out
    /// various things in development.
    #[serde(default)]
    pub dangerously_recreate: bool,

    /// SQL run once, on one connection, after the pool is up. For `SQLite`
    /// PRAGMAs prefer `sqlite.pragmas`: it applies to every connection in the
    /// pool, while this runs on whichever connection the pool hands out first.
    #[serde(default)]
    pub run_on_start: Option<String>,

    /// `SQLite`-only settings. Ignored for other databases.
    #[serde(default)]
    pub sqlite: SqliteConfig,

    /// Rails' `strict_loading_by_default`, off as there: reading the rows of an
    /// association lazily (`record.related(..).all()`) is an error, for one
    /// record too; `count`, `exists`, `find` and the aggregates run. Set it the
    /// same in development and test, or a test passes what development refuses.
    /// Load associations with the query (`includes`), or say
    /// `record.strict_loading_off()`. Applies to the whole process.
    #[serde(default)]
    pub strict_loading_by_default: bool,

    /// Rails' `query_log_tags_enabled`: end each statement with a comment
    /// naming what sent it, `/*action:show,controller:posts*/` or
    /// `/*job:SendWelcomeJob*/`. Unlike in Rails, statements stay prepared:
    /// an action's comment is the same for each request.
    #[serde(default)]
    pub query_log_tags: bool,

    /// Add the request's id to the comment of [`Self::query_log_tags`], in a
    /// job the id of the request that queued it. Each statement's text is then
    /// new, so the database keeps no prepared statements, which makes queries
    /// slower.
    #[serde(default)]
    pub query_log_request_id: bool,
}

/// The secrets do not show.
impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::credentials::masked_debug(f, "Database", self)
    }
}

/// `SQLite` settings shared by the database and the `SQLite` queue.
///
/// Loco opens every `SQLite` connection with production defaults (WAL,
/// `synchronous=NORMAL`, `busy_timeout=5000`, `foreign_keys=ON`,
/// `journal_size_limit`, `mmap_size`, `cache_size`). `pragmas` overrides
/// those or adds more, and applies to *every* connection in the pool.
///
/// ```yaml
/// database:
///   uri: sqlite://db.sqlite?mode=rwc
///   sqlite:
///     pragmas:
///       synchronous: FULL
///       cache_size: "-20000"
/// ```
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct SqliteConfig {
    /// PRAGMA name to value, merged over the defaults.
    #[serde(default)]
    pub pragmas: std::collections::BTreeMap<String, String>,
}

#[must_use]
pub fn db_min_conn() -> u32 {
    1
}

#[must_use]
pub fn db_max_conn() -> u32 {
    20
}

#[must_use]
pub fn db_connect_timeout() -> u64 {
    5000
}

#[must_use]
pub fn db_idle_timeout() -> u64 {
    300_000
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rails' `checkout_timeout` is five seconds.
    #[test]
    fn a_connection_is_waited_for_as_long_as_in_rails() {
        assert_eq!(db_connect_timeout(), 5000);
        assert_eq!(db_idle_timeout(), 300_000);
    }

    #[test]
    fn sqlite_pragmas_parse_from_yaml() {
        let cfg: SqliteConfig =
            serde_yaml::from_str("pragmas:\n  synchronous: FULL\n  cache_size: -20000").unwrap();
        assert_eq!(cfg.pragmas["synchronous"], "FULL");
        assert_eq!(cfg.pragmas["cache_size"], "-20000");
        assert!(SqliteConfig::default().pragmas.is_empty());
    }

    const BASE: &str = "uri: \"sqlite::memory:\"\nenable_logging: false\nmin_connections: 1\n\
                        max_connections: 1\nconnect_timeout: 500\nidle_timeout: 500\n";

    #[test]
    fn replica_uri_parses_from_yaml_and_defaults_to_none() {
        let cfg: Database = serde_yaml::from_str(BASE).unwrap();
        assert_eq!(cfg.replica_uri, None);
        let cfg: Database =
            serde_yaml::from_str(&format!("{BASE}replica_uri: postgres://r@replica/app\n"))
                .unwrap();
        assert_eq!(cfg.replica_uri.as_deref(), Some("postgres://r@replica/app"));
    }
}
