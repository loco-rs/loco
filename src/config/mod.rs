//! # Configuration Management
//!
//! This module defines the configuration structures and functions to manage and
//! load configuration settings for the application.

/***
=============
CONTRIBUTORS:
=============

Here's a check list when adding configuration values:

* Add the new configuration piece
* Document each field with the appropriate rustdoc comment
* Go to `starters/`, evaluate which starter needs a configuration update, and update as needed.
  apply a YAML comment above the new field or section with explanation and possible values.

Notes:
* Configuration is feature-dependent: with and without database
* Configuration is "stage" dependent: development, test, production
* We typically provide best practice values for development and test, but by-design we do not provide default values for production

***/
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use serde::{Deserialize, Serialize};
use tracing::info;

mod auth;
mod cache;
mod database;
mod errors;
mod logger;
mod mailer;
mod notifications;
mod production;
mod queue;
mod server;
mod sources;
mod storage;
mod strict;
mod template;
mod webhooks;

pub use auth::*;
pub use cache::*;
pub use database::*;
pub use errors::*;
pub use logger::*;
pub use mailer::*;
pub use notifications::*;
pub use queue::*;
pub use server::*;
pub use storage::*;
pub use webhooks::*;

#[cfg(feature = "auth")]
pub(crate) use production::session_secret_problem;
pub(crate) use production::{problems, refuse_unsafe, warn_at_start, warnings, DevelopmentSecrets};
#[cfg(loco_db)]
pub(crate) use sources::key_text;
pub(crate) use sources::{redact, Sources};
pub(crate) use strict::distance;
#[cfg(loco_db)]
pub(crate) use strict::misspelled;

use crate::{environment::Environment, scheduler, Error, Result};

static DEFAULT_FOLDER: OnceLock<PathBuf> = OnceLock::new();

fn get_default_folder() -> &'static PathBuf {
    DEFAULT_FOLDER.get_or_init(|| PathBuf::from("config"))
}

const fn default_shutdown_timeout() -> u64 {
    25_000
}

/// Main application configuration structure.
///
/// This struct encapsulates various configuration settings. The configuration
/// can be customized through YAML files for different environments.
#[derive(Clone, Deserialize, Serialize)]
#[non_exhaustive]
pub struct Config {
    pub logger: Logger,
    pub server: Server,
    #[cfg(loco_db)]
    pub database: Database,
    #[serde(default)]
    pub cache: CacheConfig,
    #[serde(default)]
    pub storage: StorageConfig,
    pub queue: Option<QueueConfig>,
    pub auth: Option<Auth>,
    #[serde(default)]
    pub workers: Workers,
    pub mailer: Option<Mailer>,
    /// Notification channels and delivery retries; see [`Notifications`].
    #[serde(default)]
    pub notifications: Option<Notifications>,
    /// Signed incoming webhooks, keyed by source name; see [`Webhook`].
    #[serde(default)]
    pub webhooks: BTreeMap<String, Webhook>,
    pub initializers: Option<Initializers>,

    /// Custom app settings
    ///
    /// Example:
    /// ```yaml
    /// settings:
    ///   allow_list:
    ///     - google.com
    ///     - apple.com
    /// ```
    /// Read it with [`Config::settings`] rather than deserializing this field
    /// by hand — that path makes a malformed block silently look like an
    /// absent one.
    #[serde(default)]
    pub settings: Option<serde_json::Value>,

    pub scheduler: Option<scheduler::Config>,

    /// How long the process may take to stop, in milliseconds, counted from
    /// the shutdown signal. Requests and background jobs in progress have
    /// this long to finish, both at the same time; what is left is cut off
    /// and logged. Keep it below the time the platform waits before it kills
    /// the process, which is often 30 seconds. `0` cuts them off at once.
    /// Default 25000.
    #[serde(default = "default_shutdown_timeout")]
    pub shutdown_timeout: u64,

    /// How errors are answered, such as `validation_response`; see
    /// [`Errors`].
    #[serde(default)]
    pub errors: Errors,

    /// The environment's decrypted credentials; read with
    /// [`Config::credential`]. Never serialized or printed.
    #[serde(skip)]
    pub(crate) credentials: crate::credentials::Credentials,

    /// Which values came from environment variables and credentials.
    #[serde(skip)]
    pub(crate) sources: Sources,

    /// What the development and test configs use as secrets. Read in
    /// production only.
    #[serde(skip)]
    pub(crate) development_secrets: DevelopmentSecrets,
}

/// Initializers configuration
///
/// Example (development): To configure settings for oauth2 or custom view
/// engine
/// ```yaml
/// # config/development.yaml
/// initializers:
///   oauth2:
///     authorization_code: # Authorization code grant type
///       # Identifier for the `OAuth2` provider. Replace 'google' with your
///       # provider's name if different, must be unique within the oauth2
///       # config.
///       - client_identifier: google
/// ```
pub type Initializers = BTreeMap<String, serde_json::Value>;

impl Config {
    /// Deserialize the `settings:` block into your own type.
    ///
    /// An absent block reads as an empty one, so a settings type whose fields
    /// all carry `#[serde(default)]` works whether or not the operator wrote
    /// the block. A block that is *present and malformed* is an error, which
    /// is the whole point of this method: the obvious hand-rolled spelling,
    /// `serde_json::from_value(..).ok().unwrap_or_default()`, cannot tell a
    /// missing block from a typo'd one and quietly runs on defaults.
    ///
    /// ```rust,no_run
    /// use serde::Deserialize;
    ///
    /// # fn run(config: &loco_rs::config::Config) -> loco_rs::Result<()> {
    /// #[derive(Debug, Default, Deserialize)]
    /// #[serde(default)]
    /// struct Settings {
    ///     page_size: u64,
    /// }
    ///
    /// let settings: Settings = config.settings()?;
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    ///
    /// When the block does not deserialize into `T`. The error does not quote
    /// a value that came from an environment variable or a credential.
    pub fn settings<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        Ok(self.read_settings()?)
    }

    /// [`Self::settings`] with the error as it is, without a backtrace.
    pub(crate) fn read_settings<T: serde::de::DeserializeOwned>(&self) -> serde_json::Result<T> {
        let empty = serde_json::Value::Object(serde_json::Map::new());
        let raw = self.settings.as_ref().unwrap_or(&empty);
        T::deserialize(raw).or_else(|err| self.settings_from_variables(raw, err))
    }

    /// The second try for `settings`, after serde failed with `err`: reads a
    /// text field that a variable fills from the variable, so `password:
    /// <%= get_env(name="PW") %>` accepts a password of digits.
    fn settings_from_variables<T: serde::de::DeserializeOwned>(
        &self,
        raw: &serde_json::Value,
        err: serde_json::Error,
    ) -> serde_json::Result<T> {
        let base = ["settings".to_string()];
        if !self.sources.touches(&base) {
            return Err(err);
        }
        let raw = serde_yaml::to_value(raw).map_err(|_| err)?;
        strict::decode(&raw, &base, &self.sources, false).map_err(serde::de::Error::custom)
    }

    /// Creates a new configuration instance based on the specified environment.
    ///
    /// # Errors
    ///
    /// Returns error when could not convert the give path to
    /// [`Config`] struct.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use loco_rs::{config::Config, environment::Environment};
    ///
    /// let config = Config::new(&Environment::Development)?;
    /// # Ok::<(), loco_rs::Error>(())
    /// ```
    pub fn new(env: &Environment) -> Result<Self> {
        let config = Self::from_folder(env, get_default_folder().as_path())?;
        Ok(config)
    }

    /// Loads configuration settings from a folder for the specified
    /// environment.
    ///
    /// # Errors
    /// Returns error when could not convert the give path to
    /// [`Config`] struct.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use loco_rs::{config::Config, environment::Environment};
    /// use std::path::Path;
    ///
    /// let config = Config::from_folder(&Environment::Development, Path::new("config"))?;
    /// # Ok::<(), loco_rs::Error>(())
    /// ```
    pub fn from_folder(env: &Environment, path: &Path) -> Result<Self> {
        // `.env*` files feed `get_env` below. Every entry point (CLI,
        // playground, `boot_test`) loads config through here.
        crate::env_vars::load_dotenv(&env.to_string());

        // `{env}.yaml` is the base configuration, `{env}.local.yaml` is an
        // optional, git-ignorable override layered on top of it. When both
        // exist they are deep-merged (local wins), rather than one file
        // replacing the other entirely.
        let files = crate::credentials::CredentialFiles::new(path, &env.to_string());
        let credentials = files.load()?;
        let _scope = crate::tera::credential_scope(credentials.clone(), &files.encrypted);

        let base_path = path.join(format!("{env}.yaml"));
        let local_path = path.join(format!("{env}.local.yaml"));

        let base_exists = base_path.exists();
        let local_exists = local_path.exists();

        let ((merged, sources), selected_path_display) = match (base_exists, local_exists) {
            (false, false) => {
                return Err(Error::NoConfig {
                    environment: env.to_string(),
                    folder: path.to_path_buf(),
                });
            }
            (true, false) => (
                Self::load_yaml_value(&base_path)?,
                base_path.display().to_string(),
            ),
            (false, true) => (
                Self::load_yaml_value(&local_path)?,
                local_path.display().to_string(),
            ),
            (true, true) => {
                let (base, base_sources) = Self::load_yaml_value(&base_path)?;
                let (local, local_sources) = Self::load_yaml_value(&local_path)?;
                let sources = base_sources.merge(local_sources);
                (
                    (merge_yaml(base, local), sources),
                    format!(
                        "{} (merged with {})",
                        base_path.display(),
                        local_path.display()
                    ),
                )
            }
        };

        info!(
            selected_path = selected_path_display,
            "loading environment from"
        );

        let mut config = Self::decode(&merged, &sources).map_err(|problem| {
            Error::YAMLFile(serde::de::Error::custom(problem), selected_path_display)
        })?;
        config.sources = sources;
        if *env == Environment::Production {
            config.development_secrets = DevelopmentSecrets::in_folder(path);
        }
        config.credentials = credentials;
        Ok(config)
    }

    /// The `scheduler:` of the environment's configuration alone. The variables
    /// that the rest of the files need may be missing.
    ///
    /// # Errors
    /// When a file cannot be read, or this part of it is wrong.
    #[cfg(feature = "cli")]
    pub(crate) fn scheduler_alone(
        env: &Environment,
        folder: &Path,
    ) -> Result<Option<scheduler::Config>> {
        crate::env_vars::load_dotenv(&env.to_string());
        let files = crate::credentials::CredentialFiles::new(folder, &env.to_string());
        let _scope = crate::tera::credential_scope(files.load()?, &files.encrypted);
        let mut found: Option<serde_yaml::Value> = None;
        for name in [format!("{env}.yaml"), format!("{env}.local.yaml")] {
            let path = folder.join(name);
            if !path.exists() {
                continue;
            }
            let block = top_level_block(&fs::read_to_string(&path)?, "scheduler");
            let (rendered, _) = template::render_file(&block, &path)?;
            let value: serde_yaml::Value = serde_yaml::from_str(&rendered)
                .map_err(|err| Error::YAMLFile(err, path.display().to_string()))?;
            if let Some(value) = value.get("scheduler").filter(|value| !value.is_null()) {
                let value = value.clone();
                found = Some(match found.take() {
                    None => value,
                    Some(base) => merge_yaml(base, value),
                });
            }
        }
        found
            .map(serde_yaml::from_value)
            .transpose()
            .map_err(|err| Error::YAMLFile(err, format!("{env}.yaml")))
    }

    /// Decodes a merged configuration. Every key must be one that Loco reads,
    /// except in `settings:` and under the names an app chooses itself.
    fn decode(
        merged: &serde_yaml::Value,
        sources: &Sources,
    ) -> std::result::Result<Self, strict::Problem> {
        let config: Self = strict::decode(merged, &[], sources, true)?;

        // `kind: Null` and `from: Bearer` take no other key, but serde does
        // not refuse one there.
        let mut unknown = Vec::new();
        for (path, tag) in [
            (vec!["cache"], "kind"),
            (vec!["storage"], "kind"),
            (vec!["auth", "jwt", "location"], "from"),
        ] {
            let path: Vec<String> = path.into_iter().map(ToString::to_string).collect();
            let bare = |kind: &str| matches!(kind, "Null" | "Bearer");
            unknown.extend(strict::extra_keys(merged, &path, tag, bare));
        }
        unknown.extend(config.misspelled_names());
        if !unknown.is_empty() {
            return Err(strict::Problem(strict::unknown_keys_message(
                &unknown, sources,
            )));
        }

        let providers = config.auth.iter().filter_map(|auth| auth.oauth.as_ref());
        for (name, provider) in providers.flat_map(|oauth| &oauth.providers) {
            if provider.strategy.is_none() && !matches!(name.as_str(), "github" | "google") {
                let path = ["auth", "oauth", "providers", name];
                let near =
                    strict::misspelled(&path[..3], [name].into_iter(), &["github", "google"]);
                let hint = near.first().map_or_else(String::new, |near| {
                    format!("did you mean `{}`? Otherwise ", near.valid[0])
                });
                return Err(strict::Problem(format!(
                    "`{}` is not a provider Loco knows: {hint}set its `strategy: generic`, with \
                     `authorize_url`, `token_url` and `userinfo_url`",
                    path.join(".")
                )));
            }
        }

        config
            .server
            .middlewares
            .cors
            .as_ref()
            .filter(|cors| cors.enable)
            .map_or(
                Ok(()),
                crate::controller::middleware::cors::Cors::check_origins,
            )
            .map_err(|err| strict::Problem(err.to_string()))?;

        // The one initializer whose shape is Loco's: a database per name.
        #[cfg(loco_db)]
        if let Some(multi_db) = merged.get("initializers").and_then(|i| i.get("multi_db")) {
            strict::decode::<Option<BTreeMap<String, Database>>>(
                multi_db,
                &["initializers".to_string(), "multi_db".to_string()],
                sources,
                true,
            )?;
        }

        Ok(config)
    }

    /// Names the app chooses that are a slip away from one that has a meaning:
    /// they would do nothing, silently.
    fn misspelled_names(&self) -> Vec<strict::UnknownKey> {
        const PARAMS: &[&str] = &[
            "access_type",
            "acr_values",
            "allow_signup",
            "audience",
            "connection",
            "display",
            "domain_hint",
            "id_token_hint",
            "include_granted_scopes",
            "login",
            "login_hint",
            "max_age",
            "nonce",
            "organization",
            "prompt",
            "resource",
            "response_mode",
            "screen_hint",
            "ui_locales",
        ];
        let mut found = Vec::new();
        let headers = self.server.middlewares.secure_headers.as_ref();
        if let Some(overrides) = headers.and_then(|headers| headers.overrides.as_ref()) {
            let place = ["server", "middlewares", "secure_headers", "overrides"];
            let resembling = crate::controller::middleware::secure_headers::resembling(overrides);
            found.extend(resembling.map(|(name, known)| strict::UnknownKey {
                path: place.into_iter().chain([name]).map(Into::into).collect(),
                valid: vec![known],
                list: false,
            }));
        }
        let providers = self.auth.iter().filter_map(|auth| auth.oauth.as_ref());
        for (name, provider) in providers.flat_map(|oauth| &oauth.providers) {
            found.extend(strict::misspelled(
                &["auth", "oauth", "providers", name, "authorize_params"],
                provider.authorize_params.keys(),
                PARAMS,
            ));
        }
        found
    }

    /// The credential at a dotted name (`smtp.password`) from the
    /// environment's encrypted credentials (`config/credentials/<env>.yml.enc`),
    /// or `None`.
    #[must_use]
    pub fn credential(&self, name: &str) -> Option<String> {
        let value = self.credentials.get(name)?;
        crate::instrumentation::scrub::credential_read(&value);
        Some(value)
    }

    /// Reads a single YAML config file, renders its template tags, and parses
    /// it into a [`serde_yaml::Value`].
    ///
    /// Templating uses the YAML-safe `<%= ... %>` delimiters (see
    /// [`template`]). Tera's native `{{ ... }}` is deprecated, and removed in 3.0.
    ///
    /// # Errors
    /// Returns an error naming `path` when the file cannot be read, rendered,
    /// or parsed as YAML.
    fn load_yaml_value(path: &Path) -> Result<(serde_yaml::Value, Sources)> {
        let content = fs::read_to_string(path)?;
        template::warn_legacy_delimiters(&content, &mut std::io::stderr());
        let (rendered, reads) = template::render_file(&content, path)?;
        let file = sources::File { content, reads };

        match serde_yaml::from_str(&rendered) {
            Ok(value) => Ok((value, Sources::of(file))),
            Err(err) => {
                let breaking = sources::breaking(&file);
                let message = if breaking.is_empty() {
                    redact(&err.to_string(), &file.reads.values().cloned().collect())
                } else {
                    let names: Vec<String> = breaking.iter().map(ToString::to_string).collect();
                    format!(
                        "the value of {} is not valid YAML where it is used; put double quotes \
                         around the `<%= .. %>` tag",
                        names.join(", ")
                    )
                };
                Err(Error::YAMLFile(
                    serde::de::Error::custom(message),
                    path.to_string_lossy().to_string(),
                ))
            }
        }
    }

    /// Get a reference to the JWT configuration.
    ///
    /// # Errors
    /// return an error when jwt token not configured
    pub fn get_jwt_config(&self) -> Result<&JWT> {
        self.auth
            .as_ref()
            .and_then(|auth| auth.jwt.as_ref())
            .map_or_else(
                || Err(Error::Any("no JWT config found".to_string().into())),
                Ok,
            )
    }
}

/// The lines of the top-level `key` of a YAML text, or none.
#[cfg(feature = "cli")]
fn top_level_block(yaml: &str, key: &str) -> String {
    let starts = |line: &str| line.starts_with(|c: char| !c.is_whitespace() && c != '#');
    let block: Vec<&str> = yaml
        .lines()
        .skip_while(|line| {
            line.strip_prefix(key)
                .is_none_or(|rest| !rest.trim_start().starts_with(':'))
        })
        .enumerate()
        .take_while(|(at, line)| *at == 0 || !starts(line))
        .map(|(_, line)| line)
        .collect();
    block.join("\n")
}

/// Deep-merges two YAML values, with `override_` taking precedence over
/// `base`.
///
/// * When both sides are mappings, the merge recurses key-by-key: keys
///   present only in `base` are kept, keys present only in `override_` are
///   added, and keys present in both are merged recursively.
/// * For any other node type (scalars, sequences, or a mismatch between a
///   mapping and a non-mapping), `override_` fully replaces `base` — in
///   particular, sequences are replaced wholesale, never concatenated.
fn merge_yaml(base: serde_yaml::Value, override_: serde_yaml::Value) -> serde_yaml::Value {
    match (base, override_) {
        (serde_yaml::Value::Mapping(mut base_map), serde_yaml::Value::Mapping(override_map)) => {
            for (key, override_value) in override_map {
                let merged_value = match base_map.remove(&key) {
                    Some(base_value) => merge_yaml(base_value, override_value),
                    None => override_value,
                };
                base_map.insert(key, merged_value);
            }
            serde_yaml::Value::Mapping(base_map)
        }
        (_, override_) => override_,
    }
}

impl Config {
    /// The merged configuration as JSON with every secret replaced by
    /// `"[secret]"`: what `cargo loco config show` prints. See
    /// [`crate::credentials::mask`] for what counts as a secret.
    ///
    /// # Errors
    /// When the configuration does not serialize.
    pub fn masked_json(&self) -> Result<serde_json::Value> {
        let mut value = serde_json::to_value(self)?;
        crate::credentials::mask(&mut value, &self.credentials, &self.sources);
        Ok(value)
    }

    /// [`Self::masked_json`] as the app of `environment` runs with it: `server.hosts` and the
    /// middlewares that are not written have the default in force.
    #[cfg(feature = "cli")]
    pub(crate) fn masked_in_force(&self, environment: &Environment) -> Result<serde_json::Value> {
        use crate::controller::middleware::host_authorization::hosts_in_force;

        let mut value = serde_json::to_value(self)?;
        let middlewares = self.server.middlewares.in_force(self, environment);
        value["server"]["middlewares"] = serde_json::to_value(middlewares)?;
        if self.server.hosts.is_none() {
            let hosts = hosts_in_force(self, environment);
            let any = hosts.is_empty() && *environment != Environment::Production;
            let hosts = if any { vec!["*".to_string()] } else { hosts };
            value["server"]["hosts"] = serde_json::to_value(hosts)?;
        }
        crate::credentials::mask(&mut value, &self.credentials, &self.sources);
        Ok(value)
    }
}

/// `Debug` shows the masked configuration, so `{:?}` of a config never prints
/// a secret.
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.masked_json() {
            Ok(v) => write!(f, "Config {v}"),
            Err(_) => f.write_str("Config { .. }"),
        }
    }
}

/// Prints the configuration as YAML with secrets masked.
impl std::fmt::Display for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let content = self
            .masked_json()
            .ok()
            .and_then(|v| serde_yaml::to_string(&v).ok())
            .unwrap_or_default();
        write!(f, "{content}")
    }
}

/// `url: <%= get_env(name="..", default="") %>` renders to `url: `, which YAML
/// reads as null.
pub(crate) fn null_is_empty<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(value)?.unwrap_or_default())
}

#[cfg(test)]
mod loading_tests;

#[cfg(test)]
mod tests {
    use tree_fs::TreeBuilder;

    use super::*;
    use crate::environment::Environment;

    #[derive(Debug, Default, Deserialize, PartialEq, Eq)]
    #[serde(default)]
    struct AppSettings {
        page_size: u64,
    }

    fn with_settings(settings: Option<serde_json::Value>) -> Config {
        Config {
            settings,
            ..crate::tests_cfg::config::test_config()
        }
    }

    /// An absent block reads as an empty one, so a fully-defaulted settings
    /// type does not force operators to write `settings: {}`.
    #[test]
    fn absent_settings_deserialize_as_defaults() {
        let settings: AppSettings = with_settings(None).settings().expect("defaults");
        assert_eq!(settings, AppSettings { page_size: 0 });
    }

    #[test]
    fn present_settings_deserialize() {
        let settings: AppSettings = with_settings(Some(serde_json::json!({"page_size": 25})))
            .settings()
            .expect("present");
        assert_eq!(settings, AppSettings { page_size: 25 });
    }

    #[test]
    fn settings_are_read_without_copying_the_block() {
        let read = |len: usize| {
            let unread = "x".repeat(len);
            let config = with_settings(Some(serde_json::json!({
                "page_size": 25,
                "unread": unread,
            })));
            allocation_counter::measure(|| {
                config.settings::<AppSettings>().expect("settings");
            })
            .bytes_total
        };
        assert_eq!(read(1), read(100_000));
    }

    /// The reason this method exists. Hand-rolling with `.ok()` cannot tell a
    /// typo'd block from a missing one, and silently runs on defaults.
    #[test]
    fn malformed_settings_are_an_error_not_a_default() {
        let err = with_settings(Some(serde_json::json!({"page_size": "twenty"})))
            .settings::<AppSettings>()
            .expect_err("a malformed block must not read as absent");
        // `Error::bt()` wraps the error when RUST_BACKTRACE is set; look through it.
        let inner = match err {
            Error::WithBacktrace { inner, .. } => *inner,
            other => other,
        };
        assert!(
            matches!(inner, Error::JSON(_)),
            "expected the deserialization error to surface, got: {inner:?}"
        );
    }

    /// A minimal, valid `test.yaml`/`test.local.yaml` body. `settings` is
    /// used as a free-form nested map to exercise the merge behavior beyond
    /// what the typed `Config` fields allow.
    const BASE_YAML: &str = r#"
logger:
  enable: false
  level: info
  format: compact
server:
  port: 5150
  host: localhost
mailer:
  stub: true
settings:
  base_only: base
  shared_map:
    a: base_a
    b: base_b
  seq:
    - 1
    - 2
    - 3
"#;

    /// An app without a database refuses this block, and one with a database
    /// needs it.
    const DATABASE_YAML: &str = if cfg!(loco_db) {
        r#"
database:
  uri: "sqlite::memory:"
  enable_logging: false
  connect_timeout: 500
  idle_timeout: 500
  min_connections: 1
  max_connections: 1
  auto_migrate: false
  dangerously_truncate: false
  dangerously_recreate: false
"#
    } else {
        ""
    };

    fn base_yaml() -> String {
        format!("{BASE_YAML}{DATABASE_YAML}")
    }

    const LOCAL_YAML: &str = r"
server:
  port: 6000
settings:
  local_only: local
  shared_map:
    b: local_b
    c: local_c
  seq:
    - 9
";

    #[test]
    fn base_and_local_are_deep_merged_with_local_precedence() {
        let tree = TreeBuilder::default()
            .drop(true)
            .add_file("test.yaml", &base_yaml())
            .add_file("test.local.yaml", LOCAL_YAML)
            .create()
            .expect("create temp config folder");

        let config =
            Config::from_folder(&Environment::Test, &tree.root).expect("merge base and local");

        // local scalar overrides base scalar
        assert_eq!(config.server.port, 6000);
        // a nested key present only in base (server.host) survives because
        // local only overrides `port`
        assert_eq!(config.server.host, "localhost");

        let settings = config.settings.expect("settings present");
        // key only in base survives
        assert_eq!(settings["base_only"], "base");
        // key only in local is added
        assert_eq!(settings["local_only"], "local");
        // nested map: base-only key survives, shared key is overridden,
        // local-only key is added
        assert_eq!(settings["shared_map"]["a"], "base_a");
        assert_eq!(settings["shared_map"]["b"], "local_b");
        assert_eq!(settings["shared_map"]["c"], "local_c");
        // sequences are replaced wholesale, never concatenated
        assert_eq!(settings["seq"], serde_json::json!([9]));
    }

    /// The unit tests beside `JWTLocationConfig` parse the enum on its own.
    /// This drives the whole loader — file read, `<%= %>` template pass, merge,
    /// typed deserialization — because the hand-written `Deserialize` uses
    /// `deserialize_any`, and a self-describing format is a precondition for
    /// that. If the loader ever routes config through a non-self-describing
    /// path, this is what notices.
    #[test]
    fn a_jwt_cookie_location_survives_the_whole_config_loader() {
        let yaml = format!(
            "{BASE_YAML}{DATABASE_YAML}auth:\n  jwt:\n    secret: shh\n    expiration: 604800\n    \
             location:\n      from: Cookie\n      name: auth_token\n"
        );

        let tree = TreeBuilder::default()
            .drop(true)
            .add_file("test.yaml", &yaml)
            .create()
            .expect("create temp config folder");

        let config =
            Config::from_folder(&Environment::Test, &tree.root).expect("load config with auth");

        let jwt = config.auth.expect("auth present").jwt.expect("jwt present");

        assert!(matches!(
            jwt.location.expect("location present"),
            JWTLocationConfig::Single(JWTLocation::Cookie { name }) if name == "auth_token"
        ));
    }

    /// And the error a real config produces names the field at fault.
    #[test]
    fn a_bad_jwt_location_in_a_real_config_names_the_problem() {
        let yaml = format!(
            "{BASE_YAML}{DATABASE_YAML}auth:\n  jwt:\n    secret: shh\n    expiration: 604800\n    \
             location:\n      from: cookie\n      name: auth_token\n"
        );

        let tree = TreeBuilder::default()
            .drop(true)
            .add_file("test.yaml", &yaml)
            .create()
            .expect("create temp config folder");

        let err = Config::from_folder(&Environment::Test, &tree.root)
            .expect_err("`cookie` is not a variant");
        let message = err.to_string();

        assert!(
            message.contains("unknown variant") && message.contains("Cookie"),
            "the loader should surface the inner error, got: {message}"
        );
    }

    #[test]
    fn only_base_present_uses_base() {
        let tree = TreeBuilder::default()
            .drop(true)
            .add_file("test.yaml", &base_yaml())
            .create()
            .expect("create temp config folder");

        let config =
            Config::from_folder(&Environment::Test, &tree.root).expect("load base-only config");

        assert_eq!(config.server.port, 5150);
        assert_eq!(
            config.settings.expect("settings present")["base_only"],
            "base"
        );
    }

    #[test]
    fn only_local_present_uses_local() {
        let tree = TreeBuilder::default()
            .drop(true)
            .add_file("test.local.yaml", &base_yaml())
            .create()
            .expect("create temp config folder");

        let config =
            Config::from_folder(&Environment::Test, &tree.root).expect("load local-only config");

        assert_eq!(config.server.port, 5150);
        assert_eq!(
            config.settings.expect("settings present")["base_only"],
            "base"
        );
    }

    #[cfg(feature = "cli")]
    #[test]
    fn the_schedule_is_read_without_the_rest() {
        let schedule = |yaml: &str| {
            let tree = TreeBuilder::default()
                .drop(true)
                .add("test.yaml", yaml)
                .create()
                .unwrap();
            Config::scheduler_alone(&Environment::Test, &tree.root)
        };
        let rest = "settings:\n  key: <%= get_env(name=\"NO_SUCH_KEY\") %>\n";
        let jobs = "scheduler:\n  jobs:\n\n  # nightly\n    a: { run: x, schedule: daily }\n";
        for yaml in [format!("{rest}{jobs}"), format!("{jobs}# next\n{rest}")] {
            let found = schedule(&yaml).unwrap().unwrap();
            assert_eq!(found.jobs["a"].run, "x");
        }
        assert!(schedule(rest).unwrap().is_none());
        let within = schedule("scheduler:\n  jobs: <%= get_env(name=\"NO_SUCH_KEY\") %>\n");
        assert!(matches!(within, Err(Error::MissingEnvVars { .. })));
    }

    #[test]
    fn neither_file_present_returns_error() {
        let tree = TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create empty temp config folder");

        let err = Config::from_folder(&Environment::Test, &tree.root)
            .expect_err("should error when no config file exists");

        assert!(matches!(err, Error::NoConfig { .. }), "{err}");
    }

    #[test]
    fn merge_yaml_replaces_sequences_instead_of_concatenating() {
        let base: serde_yaml::Value = serde_yaml::from_str("seq: [1, 2, 3]").unwrap();
        let over: serde_yaml::Value = serde_yaml::from_str("seq: [9]").unwrap();

        let merged = merge_yaml(base, over);

        assert_eq!(
            merged,
            serde_yaml::from_str::<serde_yaml::Value>("seq: [9]").unwrap()
        );
    }

    #[test]
    fn merge_yaml_recurses_into_nested_maps() {
        let base: serde_yaml::Value = serde_yaml::from_str(
            r"
a: base_a
nested:
  x: base_x
  y: base_y
",
        )
        .unwrap();
        let over: serde_yaml::Value = serde_yaml::from_str(
            r"
nested:
  y: local_y
  z: local_z
",
        )
        .unwrap();

        let merged = merge_yaml(base, over);

        let expected: serde_yaml::Value = serde_yaml::from_str(
            r"
a: base_a
nested:
  x: base_x
  y: local_y
  z: local_z
",
        )
        .unwrap();

        assert_eq!(merged, expected);
    }

    /// End-to-end guard for <https://github.com/loco-rs/loco/issues/1727>: a
    /// config written with the YAML-safe `<% %>` delimiters must (a) be valid
    /// YAML before rendering, so formatters cannot corrupt it, and (b) still
    /// resolve environment variables into correctly *typed* fields.
    #[cfg(loco_db)]
    #[test]
    fn yaml_safe_templates_are_valid_yaml_and_resolve_typed_env_values() {
        // Deliberately unique names so parallel tests cannot collide.
        const PORT_VAR: &str = "LOCO_CFG_TEST_PORT_1727";
        const LOGGING_VAR: &str = "LOCO_CFG_TEST_DB_LOGGING_1727";

        let yaml = format!(
            r#"
logger:
  enable: false
  level: <%= get_env(name="LOCO_CFG_TEST_LEVEL_1727", default="info") %>
  format: compact
server:
  port: <%= get_env(name="{PORT_VAR}", default="5150") %>
  host: localhost
mailer:
  stub: true
database:
  uri: "sqlite::memory:"
  enable_logging: <%= get_env(name="{LOGGING_VAR}", default="false") %>
  connect_timeout: <%= get_env(name="LOCO_CFG_TEST_CT_1727", default="500") %>
  idle_timeout: 500
  min_connections: 1
  max_connections: 1
  auto_migrate: false
  dangerously_truncate: false
  dangerously_recreate: false
"#
        );

        // (a) The file parses as ordinary YAML *before* any rendering, with the
        // templates sitting in plain string scalars.
        let raw: serde_yaml::Value =
            serde_yaml::from_str(&yaml).expect("templated config must be valid YAML at rest");
        assert!(raw["server"]["port"].is_string());

        // (b) Rendering resolves env vars and YAML re-types the bare results.
        // SAFETY: these variable names are unique to this test, so no other
        // thread reads or writes them concurrently.
        unsafe {
            std::env::set_var(PORT_VAR, "8080");
            std::env::set_var(LOGGING_VAR, "true");
        }

        let tree = TreeBuilder::default()
            .drop(true)
            .add("test.yaml", &yaml)
            .create()
            .unwrap();
        let config = Config::from_folder(&Environment::Test, &tree.root).unwrap();

        // SAFETY: see above — names are unique to this test.
        unsafe {
            std::env::remove_var(PORT_VAR);
            std::env::remove_var(LOGGING_VAR);
        }

        assert_eq!(
            config.server.port, 8080,
            "env var must override the default"
        );
        assert!(
            config.database.enable_logging,
            "a bool field must resolve from the environment as a real bool"
        );
        // Untouched vars fall back to their typed defaults.
        assert_eq!(config.database.connect_timeout, 500);
    }

    /// `credential(name=..)` reads the environment's encrypted credentials; the
    /// value reaches the typed config, and never the masked output.
    #[cfg(loco_db)]
    #[test]
    fn credentials_feed_the_config_and_are_masked() {
        let yaml = r#"
logger:
  enable: false
  level: info
  format: compact
server:
  port: 5150
  host: localhost
mailer:
  smtp:
    enable: true
    host: localhost
    port: 25
    secure: false
    auth:
      user: bob
      password: "<%= credential(name="smtp.password") %>"
database:
  uri: "sqlite::memory:"
  enable_logging: false
  connect_timeout: 500
  idle_timeout: 500
  min_connections: 1
  max_connections: 1
  auto_migrate: false
  dangerously_truncate: false
  dangerously_recreate: false
settings:
  partner: "<%= credential(name="partner") %>"
"#;
        let tree = TreeBuilder::default()
            .drop(true)
            .add("test.yaml", yaml)
            .create()
            .unwrap();
        let files = crate::credentials::CredentialFiles::new(&tree.root, "test");

        // No credentials file: an error naming the credential and the fix.
        let err = Config::from_folder(&Environment::Test, &tree.root)
            .unwrap_err()
            .to_string();
        assert!(err.contains("smtp.password"), "{err}");
        assert!(err.contains("credentials edit"), "{err}");

        assert!(files.ensure_key().unwrap());
        files
            .write("smtp:\n  password: correct-horse-battery\npartner: settings-only-battery\n")
            .unwrap();
        let config = Config::from_folder(&Environment::Test, &tree.root).unwrap();
        assert_eq!(
            config.credential("smtp.password").as_deref(),
            Some("correct-horse-battery")
        );
        let smtp = config.mailer.as_ref().unwrap().smtp.as_ref().unwrap();
        assert_eq!(
            smtp.auth.as_ref().unwrap().password,
            "correct-horse-battery"
        );

        let shown = config.masked_json().unwrap();
        assert_eq!(shown["mailer"]["smtp"]["auth"]["password"], "[secret]");
        assert_eq!(shown["mailer"]["smtp"]["auth"]["user"], "bob");
        for printed in [format!("{config}"), format!("{config:?}")] {
            assert!(!printed.contains("correct-horse-battery"), "{printed}");
        }
        // Nothing read it with `config.credential(..)` here, and a log hides it.
        assert!(
            !crate::instrumentation::scrub::text("signed in with settings-only-battery")
                .contains("settings-only-battery")
        );

        // A key that does not open the file names where it came from.
        std::fs::write(&files.key, "00".repeat(32)).unwrap();
        let err = Config::from_folder(&Environment::Test, &tree.root)
            .unwrap_err()
            .to_string();
        assert!(err.contains("could not decrypt"), "{err}");
        assert!(err.contains("test.key"), "{err}");
    }
}
