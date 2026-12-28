//! `DatabaseUrl`: a connection URL as typed parts.
//!
//! Rails resolves `DATABASE_URL` / `url:` into a hash and merges it over the explicit keys of a
//! configuration. Here the parts are fields, the adapter is an enum (an unknown scheme is an
//! `Error::Configuration`, not a late `AdapterNotFound`), and the merge is a method: the URL
//! wins over the explicit fields, and fields the URL leaves out keep their explicit value.

use crate::error::{Error, Result};
use crate::exec::Dialect;

/// A parsed connection URL.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct DatabaseUrl {
    /// The adapter named by the scheme (`postgres`, `postgresql` or `sqlite`, `sqlite3`).
    pub dialect: Option<Dialect>,
    /// The adapter name Rails' `protocol_adapters` gives the scheme (`mysql2`, `postgresql`, or the
    /// scheme itself when nothing maps it); set by [`DatabaseUrl::parse_any`], which also reads URLs
    /// of adapters this crate does not have.
    pub adapter: Option<String>,
    /// Host (`None` when the URL has no authority, as `sqlite:foo`).
    pub host: Option<String>,
    /// Port.
    pub port: Option<u16>,
    /// User name, percent-decoded.
    pub user: Option<String>,
    /// Password, percent-decoded.
    pub password: Option<String>,
    /// Database name (Postgres) or file path (SQLite; `:memory:` for in-memory).
    pub database: Option<String>,
    /// Query parameters, in order, percent-decoded. `user` and `password` set the matching field
    /// instead of being listed here. `dbname` stays a parameter, as Rails keeps it under its own
    /// key (`resolver_test#test_url_sub_key_merges_correctly_when_query_param`); read it with
    /// [`DatabaseUrl::database_name`].
    pub params: Vec<(String, String)>,
    /// A URL with a scheme this crate does not interpret (`jdbc:`, `http(s)://`), kept exactly
    /// as given, as Rails keeps it under the `url` key. Every other part is then empty.
    pub verbatim: Option<String>,
}

impl std::fmt::Debug for DatabaseUrl {
    /// The password is not shown (Rails `HashConfig#inspect`).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatabaseUrl")
            .field("dialect", &self.dialect)
            .field("adapter", &self.adapter)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .field("database", &self.database)
            .field("params", &crate::exec::Settings(&self.params))
            .field(
                "verbatim",
                &self.verbatim.as_deref().map(crate::exec::redact_url),
            )
            .finish()
    }
}

/// Rails' `AdapterNotFound` message for a scheme no adapter of this crate reads.
pub(crate) fn adapter_not_found(name: &str) -> Error {
    Error::Configuration(format!(
        "Database configuration specifies nonexistent '{name}' adapter. Available adapters are: postgresql, sqlite3. Ensure that the adapter is spelled correctly in config/database.yml and that you've added the necessary adapter gem to your Gemfile if it's not in the list of available adapters."
    ))
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = || std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok();
        let (byte, step) = match bytes[i] {
            b'%' => hex()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
                .map_or((b'%', 1), |v| (v, 3)),
            b'+' => (b' ', 1),
            b => (b, 1),
        };
        out.push(byte);
        i += step;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `scheme:rest`, when the URL starts with a scheme (letters, digits and `-`).
fn split_scheme(url: &str) -> Option<(&str, &str)> {
    url.split_once(':')
        .filter(|(s, _)| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

fn bad(message: impl Into<String>) -> Error {
    Error::Configuration(message.into())
}

impl DatabaseUrl {
    /// Parse `scheme://user:pass@host:port/database?key=value&..`, or the SQLite forms
    /// `sqlite3:///abs`, `sqlite3:/abs`, `sqlite3:rel`, `sqlite3::memory:`.
    ///
    /// # Errors
    /// `Error::Configuration` for a missing scheme, an unknown adapter or a bad port.
    pub fn parse(url: &str) -> Result<Self> {
        Self::parse_with(url, &Adapters::default())
    }

    /// [`DatabaseUrl::parse`] that also knows the scheme aliases of `adapters`.
    pub fn parse_with(url: &str, adapters: &Adapters) -> Result<Self> {
        let (scheme, rest) = split_scheme(url).ok_or_else(|| {
            bad(format!(
                "`{}` is not a database URL: it has no scheme",
                crate::exec::redact_url(url)
            ))
        })?;
        if scheme.eq_ignore_ascii_case("jdbc")
            || ((scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
                && rest.starts_with("//"))
        {
            return Ok(Self {
                verbatim: Some(url.to_owned()),
                ..Self::default()
            });
        }
        let dialect = match scheme {
            "postgres" | "postgresql" => Dialect::Postgres,
            "sqlite" | "sqlite3" => Dialect::Sqlite,
            other => {
                if let Some(aliased) = adapters.get(other) {
                    aliased
                } else {
                    // Rails maps a hyphenated scheme to its underscored adapter (`ibm-db` -> `ibm_db`).
                    let other = other.replace('-', "_");
                    return Err(adapter_not_found(&other));
                }
            }
        };
        Self::parse_parts(rest, Some(dialect))
    }

    /// [`DatabaseUrl::parse_with`] for configuration: the adapter is named, not required to exist.
    /// `mysql://` is `mysql2`, an unmapped scheme (`unknown://`) stays what it says, and the parts of
    /// the URL are read the way a server URL is (Rails resolves the URL into a hash first and fails
    /// to find an adapter only when it connects).
    ///
    /// # Errors
    /// `Error::Configuration` for a missing scheme or a bad port.
    pub fn parse_any(url: &str, adapters: &Adapters) -> Result<Self> {
        let Some((scheme, rest)) = split_scheme(url) else {
            return Self::parse_with(url, adapters);
        };
        let name = adapters.adapter_name(scheme);
        let known = matches!(
            scheme.to_ascii_lowercase().as_str(),
            "postgres" | "postgresql" | "sqlite" | "sqlite3"
        ) || adapters.get(scheme).is_some();
        let mut parsed = if known {
            Self::parse_with(url, adapters)?
        } else {
            Self::parse_parts(rest, None)?
        };
        parsed.adapter = Some(name);
        Ok(parsed)
    }

    /// The URL of a configuration entry: one of a scheme this crate has no adapter for keeps that adapter's
    /// name, and is refused where it is connected to or validated, as in Rails.
    fn configured(url: &str) -> Result<Self> {
        let unknown = split_scheme(url).is_some_and(|(scheme, rest)| {
            let known = ["postgres", "postgresql", "sqlite", "sqlite3", "jdbc"];
            let web = ["http", "https"]
                .iter()
                .any(|s| scheme.eq_ignore_ascii_case(s));
            let known = known.iter().any(|s| scheme.eq_ignore_ascii_case(s));
            !(known || web && rest.starts_with("//"))
        });
        if unknown {
            return Self::parse_any(url, &Adapters::default());
        }
        Self::parse(url)
    }

    fn parse_parts(rest: &str, dialect: Option<Dialect>) -> Result<Self> {
        let (rest, query) = rest.split_once('?').map_or((rest, ""), |(a, b)| (a, b));
        let mut out = Self {
            dialect,
            ..Self::default()
        };
        if dialect == Some(Dialect::Sqlite) {
            if let Some(after) = rest.strip_prefix("//") {
                // `sqlite3://host/path`: an authority is host only; the path keeps its slash.
                let (authority, path) = after.find('/').map_or((after, ""), |i| after.split_at(i));
                out.host = (!authority.is_empty()).then(|| decode(authority));
                out.database = (!path.is_empty()).then(|| decode(path));
            } else {
                out.database = (!rest.is_empty()).then(|| decode(rest));
            }
        } else if let Some(authority_and_path) = rest.strip_prefix("//") {
            let (authority, path) = authority_and_path
                .split_once('/')
                .map_or((authority_and_path, ""), |(a, p)| (a, p));
            let (userinfo, hostport) = authority
                .rsplit_once('@')
                .map_or((None, authority), |(u, h)| (Some(u), h));
            if let Some(info) = userinfo {
                let (user, password) = info
                    .split_once(':')
                    .map_or((info, None), |(u, p)| (u, Some(p)));
                out.user = (!user.is_empty()).then(|| decode(user));
                out.password = password.map(decode);
            }
            // `[::1]:5454`: an IPv6 host is bracketed, its colons are not a port separator, and the
            // brackets are not part of the host (Rails `host: "::1"`).
            let (host, port) = if let Some(inner) = hostport.strip_prefix('[') {
                let (host, after) = inner.split_once(']').ok_or_else(|| {
                    bad("the host of the database URL has an unclosed IPv6 bracket")
                })?;
                (host, after.strip_prefix(':'))
            } else {
                hostport
                    .rsplit_once(':')
                    .map_or((hostport, None), |(h, p)| (h, Some(p)))
            };
            out.host = (!host.is_empty()).then(|| decode(host));
            if let Some(port) = port {
                out.port = Some(
                    port.parse()
                        .map_err(|_| bad(
                            // Not quoted: a `/` that is not encoded in a password ends up here.
                            "the database URL has something after the host that is not a port number; write a `/`, `?` or `#` in a password as `%2F`, `%3F` or `%23`",
                        ))?,
                );
            }
            out.database = (!path.is_empty()).then(|| decode(path));
        } else {
            out.database = (!rest.is_empty()).then(|| decode(rest));
        }
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            let (key, value) = pair.split_once('=').map_or((pair, ""), |(k, v)| (k, v));
            let (key, value) = (decode(key), decode(value));
            match key.as_str() {
                "user" => out.user = Some(value),
                "password" => out.password = Some(value),
                _ => out.params.push((key, value)),
            }
        }
        Ok(out)
    }

    /// Lay this URL over `base`: every part the URL has replaces the base's, every part it
    /// leaves out keeps the base's (Rails: the `url` key beats `host`, `adapter`, ..). The adapter is one part, whether it
    /// is told by its name or its [`dialect`](Self::dialect).
    #[must_use]
    pub fn over(self, mut base: Self) -> Self {
        if self.verbatim.is_some() {
            base.verbatim = self.verbatim;
        }
        if self.dialect.is_some() || self.adapter.is_some() {
            base.dialect = self.dialect;
            base.adapter = self.adapter;
        }
        base.host = self.host.or(base.host);
        base.port = self.port.or(base.port);
        base.user = self.user.or(base.user);
        base.password = self.password.or(base.password);
        base.database = self.database.or(base.database);
        for (key, value) in self.params {
            base.params.retain(|(k, _)| *k != key);
            base.params.push((key, value));
        }
        base
    }

    /// Query parameter `key` as a `T` (`pool=5` as `u32`): `Ok(None)` when absent.
    ///
    /// # Errors
    /// `Error::Configuration` naming the key when the value does not parse (Rails raises on a
    /// pool setting of the wrong type).
    pub fn param_as<T: std::str::FromStr>(&self, key: &str) -> Result<Option<T>> {
        self.param(key)
            .map(|v| {
                v.parse()
                    .map_err(|_| bad(format!("`{key}` must be a valid value, got `{v}`")))
            })
            .transpose()
    }

    /// The database to connect to: the path (`database`), else the `dbname` parameter.
    #[must_use]
    pub fn database_name(&self) -> Option<&str> {
        self.database.as_deref().or_else(|| self.param("dbname"))
    }

    /// Rails `db_config._database=`: name the database, in the place it was named (`database`, else the
    /// `dbname` parameter).
    pub(crate) fn set_database_name(&mut self, name: &str) {
        if self.database.is_some() || !self.params.iter().any(|(k, _)| k == "dbname") {
            self.database = Some(name.to_owned());
        } else if let Some((_, v)) = self.params.iter_mut().find(|(k, _)| k == "dbname") {
            name.clone_into(v);
        }
    }

    /// The value of query parameter `key`.
    #[must_use]
    pub fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// Extra URL schemes that stand for a built-in adapter (Rails `register` of an adapter name),
/// e.g. `postgres-extended` for PostgreSQL. Matching ignores case.
#[derive(Clone, Debug, Default)]
pub struct Adapters {
    aliases: Vec<(String, Dialect)>,
}

impl Adapters {
    /// No aliases: only the built-in schemes.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Let `scheme` stand for `dialect`.
    #[must_use]
    pub fn alias(mut self, scheme: &str, dialect: Dialect) -> Self {
        // `protocol_adapters.custom_protocol` answers the scheme `custom-protocol`.
        let scheme = scheme.to_ascii_lowercase().replace('_', "-");
        self.aliases.retain(|(s, _)| *s != scheme);
        self.aliases.push((scheme, dialect));
        self
    }

    /// `ActiveRecord.protocol_adapters[scheme.tr("-", "_")] || scheme`: `sqlite` is `sqlite3`, `mysql` is
    /// `mysql2`, `postgres` is `postgresql`, an alias answers its dialect's adapter, and any other scheme
    /// is its own adapter name.
    #[must_use]
    pub fn adapter_name(&self, scheme: &str) -> String {
        if let Some(dialect) = self.get(scheme) {
            return match dialect {
                Dialect::Sqlite => "sqlite3",
                _ => "postgresql",
            }
            .to_owned();
        }
        let underscored = scheme.replace('-', "_");
        match underscored.to_ascii_lowercase().as_str() {
            "sqlite" => "sqlite3".to_owned(),
            "mysql" => "mysql2".to_owned(),
            "postgres" => "postgresql".to_owned(),
            _ => underscored,
        }
    }

    fn get(&self, scheme: &str) -> Option<Dialect> {
        self.aliases
            .iter()
            .find(|(s, _)| s.eq_ignore_ascii_case(&scheme.replace('_', "-")))
            .map(|(_, d)| *d)
    }
}

/// The per-environment connection settings of an application, and how one environment's
/// effective settings are resolved (Rails `DatabaseConfigurations` with `DATABASE_URL`).
///
/// The environment variable is not read here (no ambient state): the caller passes the URL it
/// found, as a value, to `resolve`.
#[derive(Clone, Default)]
pub struct DatabaseConfigs {
    envs: Vec<(String, DatabaseUrl, bool)>,
    /// The other named configurations of an environment (Rails' `primary`, `replica`, `animals`, ..).
    named: Vec<EnvConfig>,
    handlers: Vec<ConfigHandler>,
}

/// One named configuration of one environment (Rails `DatabaseConfigurations::HashConfig`).
#[derive(Clone)]
pub struct EnvConfig {
    /// The environment it belongs to (`development`, `test`, ..).
    pub env_name: String,
    /// Its name within the environment (`primary`, `replica`, ..).
    pub name: String,
    /// Its connection settings.
    pub url: DatabaseUrl,
    /// A replica (Rails `replica: true`).
    pub replica: bool,
    /// Whether database tasks (create, migrate, ..) run on it (Rails `database_tasks`, default `true`).
    pub database_tasks: bool,
    /// Keys of the Rails hash this crate has no field for (`custom_config: { sharded: 1 }`).
    pub extra: Vec<(String, serde_json::Value)>,
    /// The object a registered config handler made for it (Rails `register_db_config_handler`).
    pub custom: Option<CustomConfig>,
    /// It was given as a URL: no environment variable is laid over it.
    pub(crate) from_url: bool,
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "where the configuration came from is not part of it"
)]
impl std::fmt::Debug for EnvConfig {
    /// Without the values of passwords.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let extra: Vec<(&str, String)> = (self.extra.iter())
            .map(|(name, value)| {
                if crate::exec::names_secret(name) {
                    (name.as_str(), "***".to_owned())
                } else {
                    (name.as_str(), value.to_string())
                }
            })
            .collect();
        f.debug_struct("EnvConfig")
            .field("env_name", &self.env_name)
            .field("name", &self.name)
            .field("url", &self.url)
            .field("replica", &self.replica)
            .field("database_tasks", &self.database_tasks)
            .field("extra", &extra)
            .field("custom", &self.custom)
            .finish()
    }
}

/// What a config handler made for a configuration; read it back with [`CustomConfig::get`].
#[derive(Clone)]
pub struct CustomConfig(std::sync::Arc<dyn std::any::Any + Send + Sync>);

impl CustomConfig {
    /// Wrap a handler's object.
    pub fn new<T: std::any::Any + Send + Sync>(value: T) -> Self {
        Self(std::sync::Arc::new(value))
    }

    /// The object, when it is a `T`.
    #[must_use]
    pub fn get<T: std::any::Any>(&self) -> Option<&T> {
        self.0.downcast_ref::<T>()
    }
}

impl std::fmt::Debug for CustomConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CustomConfig(..)")
    }
}

/// A config handler: given a configuration, make its custom object or decline (`next` in Rails).
type ConfigHandler = std::sync::Arc<dyn Fn(&EnvConfig) -> Option<CustomConfig> + Send + Sync>;

impl EnvConfig {
    /// A primary-style configuration: not a replica, database tasks on, no extra keys.
    fn plain(env: &str, name: &str, url: DatabaseUrl) -> Self {
        Self {
            env_name: env.to_owned(),
            name: name.to_owned(),
            url,
            replica: false,
            database_tasks: true,
            extra: Vec::new(),
            custom: None,
            from_url: false,
        }
    }

    /// Rails `database_tasks?`: database tasks run on it (not a replica, and `database_tasks` not turned off).
    #[must_use]
    pub(crate) const fn runs_database_tasks(&self) -> bool {
        !self.replica && self.database_tasks
    }

    /// A replica or a configuration without database tasks is hidden from `configs_for` unless asked for.
    #[must_use]
    pub const fn hidden(&self) -> bool {
        self.replica || !self.database_tasks
    }

    /// The database it names.
    #[must_use]
    pub fn database(&self) -> Option<&str> {
        self.url.database_name()
    }

    /// Its adapter's name (Rails `adapter`): `postgresql`, `sqlite3` or the one its settings name; `None`
    /// when they name none.
    #[must_use]
    pub fn adapter(&self) -> Option<&str> {
        match self.url.dialect {
            Some(Dialect::Sqlite) => Some("sqlite3"),
            Some(_) => Some("postgresql"),
            None => self.url.adapter.as_deref(),
        }
    }

    /// Rails `validate!`: the adapter it names is one of `adapters`. A configuration that names none passes.
    ///
    /// # Errors
    /// `Error::Configuration` with Rails' `AdapterNotFound` message.
    pub fn validate(&self, adapters: &AdapterRegistry) -> Result<()> {
        self.adapter()
            .map_or(Ok(()), |name| adapters.resolve(name).map(|_| ()))
    }

    /// Rails `inspect`: the environment, the name and the adapter's class, and none of the settings.
    /// (`{:?}` shows the settings, with the password hidden.)
    ///
    /// # Errors
    /// `Error::Configuration` when `adapters` has no adapter of its name.
    pub fn inspect(&self, adapters: &AdapterRegistry) -> Result<String> {
        let class = (self.adapter()).map_or(Ok(""), |name| adapters.resolve(name))?;
        Ok(format!(
            "#<EnvConfig env_name={} name={} adapter_class={class}>",
            self.env_name, self.name
        ))
    }
}

/// What `configs_for` filters by (Rails `configs_for(env_name:, name:, include_hidden:)`). The current environment
/// (`RAILS_ENV`) is a value the caller passes, not ambient state: it is the environment a `name`-only query means.
#[derive(Clone, Copy, Debug, Default)]
pub struct ConfigsFor<'a> {
    /// Only this environment.
    pub env_name: Option<&'a str>,
    /// Only this name (the current environment when `env_name` is `None`).
    pub name: Option<&'a str>,
    /// Include replicas and configurations without database tasks.
    pub include_hidden: bool,
    /// The current environment.
    pub current_env: Option<&'a str>,
    /// Only configurations that carry this key (Rails `config_key: :custom_config`).
    pub config_key: Option<&'a str>,
}

impl std::fmt::Debug for DatabaseConfigs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatabaseConfigs")
            .field("envs", &self.envs)
            .field("named", &self.named)
            .field("handlers", &self.handlers.len())
            .finish()
    }
}

impl DatabaseConfigs {
    /// An empty set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The settings of environment `name`, replacing an earlier entry of that name.
    #[must_use]
    pub fn env(mut self, name: &str, config: DatabaseUrl) -> Self {
        self.envs.retain(|(n, ..)| n != name);
        self.envs.push((name.to_owned(), config, false));
        self
    }

    /// Add a named configuration of environment `env` (Rails' second level of `database.yml`).
    #[must_use]
    pub fn named(mut self, env: &str, name: &str, url: DatabaseUrl) -> Self {
        self.named.push(EnvConfig::plain(env, name, url));
        self
    }

    /// [`DatabaseConfigs::named_hidden`] with the keys the hash has beyond the connection settings
    /// (`custom_config: { sharded: 1 }`), for a config handler to read.
    #[must_use]
    pub fn named_with(
        mut self,
        env: &str,
        name: &str,
        url: DatabaseUrl,
        replica: bool,
        extra: Vec<(String, serde_json::Value)>,
    ) -> Self {
        self.named.push(EnvConfig {
            replica,
            extra,
            ..EnvConfig::plain(env, name, url)
        });
        self
    }

    /// Rails `DatabaseConfigurations.register_db_config_handler`: for each configuration, `handler`
    /// may make a custom object (read it with [`CustomConfig::get`]); the first handler that answers
    /// wins, and a configuration none answers keeps the plain settings.
    #[must_use]
    pub fn register_handler(
        mut self,
        handler: impl Fn(&EnvConfig) -> Option<CustomConfig> + Send + Sync + 'static,
    ) -> Self {
        self.handlers.push(std::sync::Arc::new(handler));
        self
    }

    /// [`DatabaseConfigs::named`] as a replica or without database tasks (a hidden configuration).
    #[must_use]
    pub fn named_hidden(
        mut self,
        env: &str,
        name: &str,
        url: DatabaseUrl,
        replica: bool,
        database_tasks: bool,
    ) -> Self {
        self.named.push(EnvConfig {
            replica,
            database_tasks,
            ..EnvConfig::plain(env, name, url)
        });
        self
    }

    /// Rails `configurations.empty?`.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.envs.is_empty() && self.named.is_empty()
    }

    /// Every configuration, in the order given: an environment's single entry is its `primary`.
    #[must_use]
    pub fn configurations(&self) -> Vec<EnvConfig> {
        let mut out: Vec<EnvConfig> = self
            .envs
            .iter()
            .map(|(env, url, _)| EnvConfig::plain(env, "primary", url.clone()))
            .collect();
        out.extend(self.named.iter().cloned());
        for config in &mut out {
            config.custom = self.handlers.iter().find_map(|h| h(config));
        }
        out
    }

    /// Rails `configs_for(env_name:, include_hidden: true).each { |c| c._database = .. }`: give every
    /// configuration of `env` the database name `rename` makes of its current one. Each keeps its place,
    /// so the order of the configurations does not change.
    pub(crate) fn rename_databases(&mut self, env: &str, mut rename: impl FnMut(&str) -> String) {
        for (name, url, _) in &mut self.envs {
            if name == env
                && let Some(db) = url.database_name().map(str::to_owned)
            {
                url.set_database_name(&rename(&db));
            }
        }
        for config in &mut self.named {
            if config.env_name == env
                && let Some(db) = config.url.database_name().map(str::to_owned)
            {
                config.url.set_database_name(&rename(&db));
            }
        }
    }

    /// Rails `configs_for`: the configurations matching `query`, hidden ones left out unless asked for.
    #[must_use]
    pub fn configs_for(&self, query: ConfigsFor<'_>) -> Vec<EnvConfig> {
        let env = query
            .env_name
            .or_else(|| query.current_env.filter(|_| query.name.is_some()));
        self.configurations()
            .into_iter()
            .filter(|c| env.is_none_or(|e| c.env_name == e))
            .filter(|c| query.name.is_none_or(|n| c.name == n))
            .filter(|c| query.include_hidden || !c.hidden())
            .filter(|c| {
                query
                    .config_key
                    .is_none_or(|key| c.extra.iter().any(|(k, _)| k == key))
            })
            .collect()
    }

    /// Rails `ActiveRecord::ConnectionHandling::DEFAULT_ENV`: `RAILS_ENV`, else `RACK_ENV`, else `default_env`. The values are
    /// passed in (nothing is read from the process); an empty string counts as unset.
    #[must_use]
    pub fn default_env(rails_env: Option<&str>, rack_env: Option<&str>) -> String {
        [rails_env, rack_env]
            .into_iter()
            .flatten()
            .find(|e| !e.is_empty())
            .unwrap_or("default_env")
            .to_owned()
    }

    /// Rails `find_db_config(env)`: the configuration named `env` in the current environment, else the first one
    /// of environment `env`.
    #[must_use]
    pub fn find_db_config(&self, env: &str, current_env: &str) -> Option<EnvConfig> {
        let all = self.configurations();
        all.iter()
            .find(|c| c.env_name == current_env && c.name == env)
            .or_else(|| all.iter().find(|c| c.env_name == env))
            .cloned()
    }

    /// The settings of environment `name` given as a URL (Rails `url:` sub-key, or a string
    /// entry). Such an entry is already the whole answer: the `DATABASE_URL` the caller
    /// found is not laid over it.
    ///
    /// # Errors
    /// `Error::Configuration` when `url` does not parse.
    pub fn env_url(mut self, name: &str, url: &str) -> Result<Self> {
        let config = DatabaseUrl::configured(url)?;
        self.envs.retain(|(n, ..)| n != name);
        self.envs.push((name.to_owned(), config, true));
        Ok(self)
    }

    /// An entry with a `url:` among other keys (Rails `{ url: .., max_connections: 3 }`): the parts of `url` are
    /// laid over `config`, and no environment variable over the result.
    ///
    /// # Errors
    /// `Error::Configuration` when `url` does not parse.
    pub fn env_url_over(mut self, name: &str, url: &str, config: DatabaseUrl) -> Result<Self> {
        let config = laid_over(url, config)?;
        self.envs.retain(|(n, ..)| n != name);
        self.envs.push((name.to_owned(), config, true));
        Ok(self)
    }

    /// [`named`](Self::named) given as a URL (Rails' `url:` sub-key): the whole answer, over which no environment
    /// variable is laid.
    ///
    /// # Errors
    /// `Error::Configuration` when `url` does not parse.
    pub fn named_url(mut self, env: &str, name: &str, url: &str) -> Result<Self> {
        let mut config = EnvConfig::plain(env, name, DatabaseUrl::configured(url)?);
        config.from_url = true;
        self.named.push(config);
        Ok(self)
    }

    /// The configurations as Rails builds them from `database.yml` and the environment: over each one of the
    /// environment `current` its own `<NAME>_DATABASE_URL` is laid, and over `primary`, when that is not set,
    /// `DATABASE_URL`. An environment with no configuration has its `primary` from the URL alone. `variable` answers the
    /// value of an environment variable (nothing is read from the process here); an empty one counts as unset.
    ///
    /// # Errors
    /// `Error::Configuration` when a URL does not parse.
    pub fn with_urls(
        mut self,
        current: &str,
        variable: impl Fn(&str) -> Option<String>,
    ) -> Result<Self> {
        let url_of = |name: &str| {
            let own = format!("{}_DATABASE_URL", name.to_uppercase());
            let shared = (name == "primary").then_some("DATABASE_URL");
            std::iter::once(own.as_str())
                .chain(shared)
                .filter_map(&variable)
                .find(|url| !url.is_empty())
        };
        let known = self.envs.iter().any(|(env, ..)| env == current)
            || self.named.iter().any(|config| config.env_name == current);
        if !known {
            if let Some(url) = url_of("primary") {
                self.envs
                    .push((current.to_owned(), DatabaseUrl::configured(&url)?, true));
            }
            return Ok(self);
        }
        for (env, config, from_url) in &mut self.envs {
            if env == current
                && !*from_url
                && let Some(url) = url_of("primary")
            {
                *config = laid_over(&url, std::mem::take(config))?;
                *from_url = true;
            }
        }
        for config in &mut self.named {
            if config.env_name == current
                && !config.from_url
                && let Some(url) = url_of(&config.name)
            {
                config.url = laid_over(&url, std::mem::take(&mut config.url))?;
                config.from_url = true;
            }
        }
        Ok(self)
    }

    /// Every environment's settings, with `url` (the `DATABASE_URL`) laid over `current`'s
    /// alone: the other environments keep what they were given. An environment of
    /// [`named`](Self::named) configurations answers its `primary`; [`with_urls`](Self::with_urls) answers them all.
    pub fn resolve_all(
        &self,
        current: &str,
        url: Option<&str>,
    ) -> Result<Vec<(String, DatabaseUrl)>> {
        let mut out: Vec<(String, DatabaseUrl)> = self
            .envs
            .iter()
            .map(|(n, c, _)| (n.clone(), c.clone()))
            .collect();
        for config in self.named.iter().filter(|c| c.name == "primary") {
            if !out.iter().any(|(n, _)| *n == config.env_name) {
                out.push((config.env_name.clone(), config.url.clone()));
            }
        }
        if url.is_some() && !out.iter().any(|(n, _)| n == current) {
            out.push((current.to_owned(), self.resolve(current, url)?));
        } else if let Some(entry) = out.iter_mut().find(|(n, _)| n == current) {
            entry.1 = self.resolve(current, url)?;
        }
        Ok(out)
    }

    /// The settings of environment `name` with `url` (the `DATABASE_URL` the caller found, or
    /// a `url:` key) laid over them. An environment of [`named`](Self::named) configurations resolves to its `primary`, one
    /// with no entry to the URL alone. A `name` that is a URL itself (`postgres://localhost/foo`) is the whole
    /// answer, as it is for Rails' `resolve`.
    ///
    /// # Errors
    /// `Error::Configuration` when `url` does not parse, or when neither an entry nor a URL
    /// exists for `name`.
    pub fn resolve(&self, name: &str, url: Option<&str>) -> Result<DatabaseUrl> {
        if split_scheme(name).is_some() {
            return DatabaseUrl::configured(name);
        }
        let base = self
            .envs
            .iter()
            .find(|(n, ..)| n == name)
            .map(|(_, c, from_url)| (c.clone(), *from_url))
            .or_else(|| {
                let mut named = self.named.iter();
                named
                    .find(|c| c.env_name == name && c.name == "primary")
                    .map(|c| (c.url.clone(), c.from_url))
            });
        // An entry that came from a `url:` sub-key beats `DATABASE_URL`.
        let (base, url) = match base {
            Some((c, true)) => (Some(c), None),
            Some((c, false)) => (Some(c), url),
            None => (None, url),
        };
        match (base, url) {
            (Some(base), Some(url)) => laid_over(url, base),
            (Some(base), None) => Ok(base),
            (None, Some(url)) => DatabaseUrl::configured(url),
            (None, None) => Err(bad(format!(
                "no database configuration for environment `{name}`"
            ))),
        }
    }
}

/// `url` over the settings `base` of an entry.
fn laid_over(url: &str, mut base: DatabaseUrl) -> Result<DatabaseUrl> {
    // `DATABASE_URL=foo`: no scheme but an entry to merge into, so it names the database
    // (Rails `test_resolver_with_database_uri_containing_only_database_name`).
    if !url.contains(':') && !url.is_empty() {
        base.database = Some(url.to_owned());
        return Ok(base);
    }
    Ok(DatabaseUrl::configured(url)?.over(base))
}

/// The database adapters a configuration can name (Rails `ActiveRecord::ConnectionAdapters.register` /
/// `resolve`): a name and the class that implements it.
#[derive(Clone, Debug)]
pub struct AdapterRegistry {
    adapters: Vec<(String, String)>,
}

impl Default for AdapterRegistry {
    /// The adapters Rails ships.
    fn default() -> Self {
        Self {
            adapters: [
                ("abstract", "AbstractAdapter"),
                ("mysql2", "Mysql2Adapter"),
                ("postgresql", "PostgreSQLAdapter"),
                ("sqlite3", "SQLite3Adapter"),
                ("trilogy", "TrilogyAdapter"),
            ]
            .map(|(n, c)| (n.to_owned(), c.to_owned()))
            .to_vec(),
        }
    }
}

impl AdapterRegistry {
    /// `register(name, class_name)`: a later registration of a name replaces the earlier.
    pub fn register(&mut self, name: &str, class_name: &str) {
        self.adapters.retain(|(n, _)| n != name);
        self.adapters.push((name.to_owned(), class_name.to_owned()));
        self.adapters.sort();
    }

    /// `resolve(name)`: the class of the adapter, or the `AdapterNotFound` message Rails gives.
    ///
    /// # Errors
    /// `Error::Configuration` when no adapter is registered under `name`.
    pub fn resolve(&self, name: &str) -> Result<&str> {
        self.adapters
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, class)| class.as_str())
            .ok_or_else(|| {
                let available: Vec<&str> = self.adapters.iter().map(|(n, _)| n.as_str()).collect();
                bad(format!(
                    "Database configuration specifies nonexistent '{name}' adapter. Available adapters are: {}. Ensure that the adapter is spelled correctly in config/database.yml and that you've added the necessary adapter gem to your Gemfile if it's not in the list of available adapters.",
                    available.join(", ")
                ))
            })
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
mod adapter_tests {
    use super::*;

    #[test]
    fn protocol_names_map_like_rails_and_fall_through() {
        let a = Adapters::new().alias("potato", Dialect::Postgres);
        assert_eq!(a.adapter_name("mysql"), "mysql2");
        assert_eq!(a.adapter_name("postgres"), "postgresql");
        assert_eq!(a.adapter_name("sqlite"), "sqlite3");
        assert_eq!(a.adapter_name("potato"), "postgresql");
        assert_eq!(a.adapter_name("some-thing"), "some_thing");
        let url = DatabaseUrl::parse_any("mysql://u:p@h:3306/db", &a).unwrap();
        assert_eq!(url.adapter.as_deref(), Some("mysql2"));
        assert_eq!(
            (url.host.as_deref(), url.port, url.database.as_deref()),
            (Some("h"), Some(3306), Some("db"))
        );
    }

    #[test]
    fn registry_lists_adapters_in_the_error() {
        let mut r = AdapterRegistry::default();
        let e = r.resolve("fake").unwrap_err().to_string();
        assert!(
            e.contains("Available adapters are: abstract, mysql2, postgresql, sqlite3, trilogy."),
            "{e}"
        );
        r.register("fake", "FakeActiveRecordAdapter");
        assert_eq!(r.resolve("fake").unwrap(), "FakeActiveRecordAdapter");
        assert!(r
            .resolve("x")
            .unwrap_err()
            .to_string()
            .contains("abstract, fake, mysql2"));
    }
}

/// The program, arguments and environment `rails dbconsole` runs for a configuration (Rails
/// `PostgreSQLAdapter.dbconsole` / `SQLite3Adapter.dbconsole`, which then `exec` the command).
#[derive(Clone, PartialEq, Eq)]
pub struct DbConsoleCommand {
    /// The command line program (`psql`, `sqlite3`, or the configured alternative such as `pgcli`).
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// The environment variables it needs (`PGUSER`, `PGHOST`, ..), in the order Rails sets them.
    pub env: Vec<(String, String)>,
}

/// Without the password in the environment.
impl std::fmt::Debug for DbConsoleCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DbConsoleCommand")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("env", &crate::exec::Settings(&self.env))
            .finish()
    }
}

impl DbConsoleCommand {
    /// The value of environment variable `name`.
    #[must_use]
    pub fn env(&self, name: &str) -> Option<&str> {
        self.env
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// What `dbconsole(config, options)` takes.
#[derive(Clone, Debug, Default)]
pub struct DbConsoleOptions {
    /// `include_password: true`: put the password in `PGPASSWORD`.
    pub include_password: bool,
    /// SQLite `mode: "html"`: `-html`.
    pub mode: Option<String>,
    /// SQLite `header: true`: `-header`.
    pub header: bool,
    /// The root a relative SQLite path is taken from (Rails `Rails.root`; the working directory without one).
    pub root: Option<std::path::PathBuf>,
    /// `ActiveRecord.database_cli[adapter]` / the config's `database_cli`: the program to run.
    pub cli: Option<String>,
}

fn expand_path(path: &str, root: Option<&std::path::Path>) -> String {
    use std::path::{Component, PathBuf};
    let joined = if std::path::Path::new(path).is_absolute() {
        PathBuf::from(path)
    } else {
        root.map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default()
            .join(path)
    };
    let mut out = PathBuf::new();
    for part in joined.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out.to_string_lossy().into_owned()
}

impl EnvConfig {
    /// The command `rails dbconsole` would run for this configuration.
    ///
    /// # Errors
    /// `Error::Configuration` when the configuration names no database, or an adapter without a console.
    pub fn dbconsole(&self, options: &DbConsoleOptions) -> Result<DbConsoleCommand> {
        let database = self
            .database()
            .ok_or_else(|| bad("the configuration names no database"))?
            .to_owned();
        match self.url.dialect {
            Some(Dialect::Postgres) => {
                let param = |key: &str| self.url.param(key).map(str::to_owned);
                let mut env: Vec<(String, String)> = Vec::new();
                let mut set = |name: &str, value: Option<String>| {
                    if let Some(value) = value {
                        env.push((name.to_owned(), value));
                    }
                };
                set("PGUSER", self.url.user.clone());
                set("PGHOST", self.url.host.clone());
                set("PGPORT", self.url.port.map(|p| p.to_string()));
                set(
                    "PGPASSWORD",
                    self.url
                        .password
                        .clone()
                        .filter(|_| options.include_password),
                );
                set("PGSSLMODE", param("sslmode"));
                set("PGSSLCERT", param("sslcert"));
                set("PGSSLKEY", param("sslkey"));
                set("PGSSLROOTCERT", param("sslrootcert"));
                if let Some((_, serde_json::Value::Object(variables))) =
                    self.extra.iter().find(|(k, _)| k == "variables")
                {
                    let flags: Vec<String> = variables
                        .iter()
                        .filter_map(|(name, value)| {
                            let text = match value {
                                serde_json::Value::String(s) => s.clone(),
                                other => other.to_string(),
                            };
                            (text != ":default").then(|| {
                                let escaped = text.replace('\\', "\\\\").replace(' ', "\\ ");
                                format!("-c {name}={escaped}")
                            })
                        })
                        .collect();
                    set("PGOPTIONS", Some(flags.join(" ")));
                }
                Ok(DbConsoleCommand {
                    program: options.cli.clone().unwrap_or_else(|| "psql".to_owned()),
                    args: vec![database],
                    env,
                })
            }
            Some(Dialect::Sqlite) => {
                let mut args = Vec::new();
                if let Some(mode) = &options.mode {
                    args.push(format!("-{mode}"));
                }
                if options.header {
                    args.push("-header".to_owned());
                }
                args.push(expand_path(&database, options.root.as_deref()));
                Ok(DbConsoleCommand {
                    program: options.cli.clone().unwrap_or_else(|| "sqlite3".to_owned()),
                    args,
                    env: Vec::new(),
                })
            }
            None => Err(bad("this adapter has no database console")),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod dbconsole_tests {
    use super::*;

    fn config(url: &str) -> EnvConfig {
        DatabaseConfigs::new()
            .named("test", "primary", DatabaseUrl::parse(url).unwrap())
            .configurations()
            .remove(0)
    }

    #[test]
    fn postgres_command_and_environment() {
        let c =
            config("postgres://user:q1w2e3@host:5432/db?sslmode=verify-full&sslrootcert=root.crt");
        let cmd = c.dbconsole(&DbConsoleOptions::default()).unwrap();
        assert_eq!(
            (cmd.program.as_str(), cmd.args.as_slice()),
            ("psql", ["db".to_owned()].as_slice())
        );
        assert_eq!(cmd.env("PGUSER"), Some("user"));
        assert_eq!(cmd.env("PGHOST"), Some("host"));
        assert_eq!(cmd.env("PGPORT"), Some("5432"));
        assert_eq!(cmd.env("PGPASSWORD"), None);
        assert_eq!(cmd.env("PGSSLMODE"), Some("verify-full"));
        assert_eq!(cmd.env("PGSSLROOTCERT"), Some("root.crt"));
        let with = c
            .dbconsole(&DbConsoleOptions {
                include_password: true,
                ..DbConsoleOptions::default()
            })
            .unwrap();
        assert_eq!(with.env("PGPASSWORD"), Some("q1w2e3"));
    }

    #[test]
    fn postgres_variables_become_pgoptions() {
        let mut c = config("postgres:///db");
        c.extra.push((
            "variables".into(),
            serde_json::json!({ "search_path": "my_schema, default, \\my_schema", "statement_timeout": 5000, "lock_timeout": ":default" }),
        ));
        let cmd = c.dbconsole(&DbConsoleOptions::default()).unwrap();
        assert_eq!(
            cmd.env("PGOPTIONS"),
            Some("-c search_path=my_schema,\\ default,\\ \\\\my_schema -c statement_timeout=5000")
        );
    }

    #[test]
    fn sqlite_arguments() {
        let c = config("sqlite3:/tmp/db.sqlite3");
        let o = DbConsoleOptions {
            mode: Some("html".into()),
            header: true,
            ..DbConsoleOptions::default()
        };
        let cmd = c.dbconsole(&o).unwrap();
        assert_eq!(cmd.program, "sqlite3");
        assert_eq!(cmd.args, ["-html", "-header", "/tmp/db.sqlite3"]);
        let rel = config("sqlite3:config/db.sqlite3");
        let o = DbConsoleOptions {
            root: Some("/app/x/../y".into()),
            cli: Some("sqlitecli".into()),
            ..DbConsoleOptions::default()
        };
        let cmd = rel.dbconsole(&o).unwrap();
        assert_eq!(
            (cmd.program.as_str(), cmd.args),
            ("sqlitecli", vec!["/app/y/config/db.sqlite3".to_owned()])
        );
    }
}

// ---- parallel-test databases (Rails `ActiveRecord::TestDatabases`) ------------------------------

/// The parallel-test database hooks.
pub struct TestDatabases;

impl TestDatabases {
    /// Rails `TestDatabases.create_and_load_schema(i, env_name:)`: every configuration of `env_name`
    /// (replicas included) is renamed `<database>_<i>`, and `reconstruct` runs for each one that
    /// runs database tasks (Rails `reconstruct_from_schema`). The order of the configurations is kept.
    pub fn create_and_load_schema(
        configs: &mut DatabaseConfigs,
        i: usize,
        env_name: &str,
        mut reconstruct: impl FnMut(&EnvConfig, &DatabaseConfigs) -> Result<()>,
    ) -> Result<()> {
        configs.rename_databases(env_name, |db| format!("{db}_{i}"));
        let all = configs.configs_for(ConfigsFor {
            env_name: Some(env_name),
            include_hidden: true,
            ..ConfigsFor::default()
        });
        for config in all {
            if config.runs_database_tasks() {
                reconstruct(&config, configs)?;
            }
        }
        Ok(())
    }

    /// The after-fork hook of worker `i`: `create_and_load_schema`, but only when `parallelize` (Rails
    /// `ActiveSupport.parallelize_test_databases`) is on.
    pub fn after_fork(
        configs: &mut DatabaseConfigs,
        i: usize,
        env_name: &str,
        parallelize: bool,
        reconstruct: impl FnMut(&EnvConfig, &DatabaseConfigs) -> Result<()>,
    ) -> Result<()> {
        if parallelize {
            Self::create_and_load_schema(configs, i, env_name, reconstruct)
        } else {
            Ok(())
        }
    }
}
