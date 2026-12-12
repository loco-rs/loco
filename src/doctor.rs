//! Doctor module for health checks and diagnostics.
//!
//! This module provides health checks for various components of a Loco application.
//!
//! # Initializer Health Checks
//!
//! Initializers can now provide their own health checks by implementing the `check` method
//! on the `Initializer` trait. This allows each initializer to validate its configuration
//! and test its connections during the doctor command.
//!
//! When you run `cargo loco doctor`, any initializers that implement the `check` method
//! will have their health checks executed and displayed in the output.

mod wiring;

use colored::Colorize;
use regex::Regex;
use semver::Version;
use std::fmt::Write;
use std::{
    collections::{BTreeMap, HashMap},
    process::Command,
    sync::OnceLock,
};

use crate::{
    bgworker,
    config::{self, Config, QueueConfig},
    depcheck, Error, Result,
};

const SEAORM_INSTALLED: &str = "SeaORM CLI is installed";
const SEAORM_NOT_INSTALLED: &str = "SeaORM CLI was not found";
const SEAORM_NOT_FIX: &str = r"To fix, run:
      $ cargo install sea-orm-cli";
const QUEUE_CONN_OK: &str = "queue connection: success";
const QUEUE_CONN_FAILED: &str = "queue connection: failed";
const QUEUE_NOT_CONFIGURED: &str = "queue not configured?";

// versions health
const MIN_SEAORMCLI_VER: &str = "2.0.0-rc";
static MIN_DEP_VERSIONS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
static RE_CRATE_VERSION: OnceLock<Regex> = OnceLock::new();

fn get_re_crate_version() -> &'static Regex {
    RE_CRATE_VERSION.get_or_init(|| Regex::new(r#"(?m)^[^"]*"([^"]+)""#).unwrap())
}

fn get_min_dep_versions() -> &'static HashMap<&'static str, &'static str> {
    MIN_DEP_VERSIONS.get_or_init(|| {
        let mut min_vers = HashMap::new();

        min_vers.insert("tokio", "1.33.0");
        min_vers.insert("sea-orm", "2.0.0-rc");
        min_vers.insert("validator", "0.20.0");
        min_vers.insert("axum", "0.8.1");

        min_vers
    })
}

/// Check latest crate version in crates.io
///
/// # Errors
///
/// This function will return an error if it fails
pub fn check_cratesio_version(crate_name: &str, current_version: &str) -> Result<Option<String>> {
    // Use cargo search to get the latest version
    let output = Command::new("cargo")
        .args(["search", crate_name, "--limit", "1"])
        .output()
        .map_err(|e| Error::Message(format!("Failed to run cargo search: {e}")))?;

    let output_str = String::from_utf8(output.stdout)
        .map_err(|e| Error::Message(format!("Invalid output from cargo search: {e}")))?;

    // Parse the version from cargo search output
    // Output format is: crate_name = "version"
    let latest_version = get_re_crate_version()
        .captures(&output_str)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str())
        .ok_or_else(|| {
            Error::Message("Could not find version in cargo search output".to_string())
        })?;

    // Parse versions for comparison
    let current = Version::parse(current_version)
        .map_err(|e| Error::Message(format!("Invalid current version: {e}")))?;
    let latest = Version::parse(latest_version)
        .map_err(|e| Error::Message(format!("Invalid latest version: {e}")))?;

    // Compare versions
    if latest > current {
        Ok(Some(latest_version.to_string()))
    } else {
        Ok(None)
    }
}

/// Represents different resources that can be checked.
#[derive(PartialOrd, PartialEq, Eq, Ord, Debug)]
#[non_exhaustive]
pub enum Resource {
    /// Settings that are safe in development and dangerous in production.
    ProductionSafety,
    SeaOrmCLI,
    Database,
    Queue,
    Deps,
    PublishedLocoVersion,
    Initializer(String),
    /// Hand-written code that exists but is never reached
    /// (`cargo loco doctor --wiring`).
    Wiring,
    /// Which `.env*` files fed config rendering, and whether they are safe.
    Dotenv,
    /// Route conflicts (which stop the boot) and suspicious routes.
    Routes,
}

/// The boot-time route check, without booting: every conflict the router
/// would refuse, and the routes that are probably a mistake.
#[must_use]
pub fn check_routes<H: crate::app::Hooks>(app_context: &crate::app::AppContext) -> Check {
    let entries = crate::boot::list_route_entries::<H>(app_context);
    let report = crate::controller::route_table::check(&entries);
    if !report.errors.is_empty() {
        return Check {
            status: CheckStatus::NotOk,
            message: format!("routes: {} conflict(s)", report.errors.len()),
            description: Some(report.error_message()),
        };
    }
    Check {
        status: CheckStatus::Ok,
        message: format!("routes: {} routed, no conflicts", entries.len()),
        description: (!report.warnings.is_empty()).then(|| report.warning_message()),
    }
}

/// Represents the status of a resource check.
#[derive(Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    NotOk,
    NotConfigure,
}

/// Represents the result of a resource check.
#[derive(Debug)]
pub struct Check {
    /// The status of the check.
    pub status: CheckStatus,
    /// A message describing the result of the check.
    pub message: String,
    /// Additional information or instructions related to the check.
    pub description: Option<String>,
}

impl Check {
    #[must_use]
    pub fn valid(&self) -> bool {
        self.status != CheckStatus::NotOk
    }
    /// Convert to a Result type
    ///
    /// # Errors
    ///
    /// This function will return an error if Check fails
    pub fn to_result(&self) -> Result<()> {
        if self.valid() {
            Ok(())
        } else {
            Err(Error::Message(format!(
                "{} {}",
                self.message,
                self.description.clone().unwrap_or_default()
            )))
        }
    }
}

impl std::fmt::Display for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let icon = match self.status {
            CheckStatus::Ok => "✅",
            CheckStatus::NotOk => "❌",
            CheckStatus::NotConfigure => "⚠️",
        };

        write!(
            f,
            "{} {}{}",
            icon,
            self.message,
            self.description
                .as_ref()
                .map(|d| format!("\n   {d}"))
                .unwrap_or_default()
        )
    }
}

/// Runs checks for all configured resources.
/// # Errors
/// Error when one of the checks fail
pub async fn run_all<H: crate::app::Hooks>(
    app_context: &crate::app::AppContext,
    production: bool,
) -> Result<BTreeMap<Resource, Check>> {
    let mut checks = BTreeMap::from(
        #[cfg(loco_any_db)]
        [(
            Resource::Database,
            check_db(&app_context.config.database).await,
        )],
        #[cfg(not(loco_any_db))]
        [],
    );

    if app_context.config.workers.mode == config::WorkerMode::BackgroundQueue {
        checks.insert(Resource::Queue, check_queue(&app_context.config).await);
    }

    // Add initializer checks
    if let Ok(initializers) = H::initializers(app_context).await {
        for initializer in initializers {
            if let Ok(Some(mut check)) = initializer.check(app_context).await {
                // Format the message to include "Initializer [name]: " prefix
                check.message = format!("Initializer {}: {}", initializer.name(), check.message);
                checks.insert(Resource::Initializer(initializer.name()), check);
            }
        }
    }

    let dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    checks.insert(Resource::Dotenv, check_dotenv(&dir, production));
    checks.insert(Resource::Routes, check_routes::<H>(app_context));

    if production {
        checks.insert(
            Resource::ProductionSafety,
            check_production_safety(&app_context.config),
        );
    } else {
        checks.insert(Resource::Deps, check_deps()?);
        checks.insert(Resource::SeaOrmCLI, check_seaorm_cli()?);
        checks.insert(
            Resource::PublishedLocoVersion,
            check_published_loco_version()?,
        );
    }

    Ok(checks)
}

/// Finds code that exists but is never reached.
///
/// That is a file under `src/controllers`,
/// `workers`, `tasks`, `mailers` or `initializers` that its `mod.rs` does not
/// declare, and a worker, task or controller that the app's hooks
/// ([`Hooks::connect_workers`](crate::app::Hooks::connect_workers),
/// [`register_tasks`](crate::app::Hooks::register_tasks),
/// [`routes`](crate::app::Hooks::routes)) never register. Each problem names
/// the line to add. This is `cargo loco doctor --wiring`; it is not part of
/// [`run_all`].
///
/// The hooks are called once to see what they register: workers against a
/// queue with no provider, so nothing connects to Redis or the database.
///
/// `root` is the app directory (the one holding `src/`).
///
/// # Errors
/// Reserved for failures that stop the checks from running at all; problems
/// found in the app are returned as [`Check`]s.
pub async fn check_wiring<H: crate::app::Hooks>(
    ctx: &crate::app::AppContext,
    root: &std::path::Path,
) -> Result<Vec<Check>> {
    wiring::check::<H>(ctx, root).await
}

/// Records, while `check_wiring` runs the app's hooks, that a worker was
/// registered. Does nothing otherwise.
pub(crate) fn record_worker(type_name: &str) {
    wiring::record(|recorded| recorded.workers.push(type_name.to_string()));
}

/// Records that a task was registered. Does nothing outside `check_wiring`.
pub(crate) fn record_task(type_name: &str) {
    wiring::record(|recorded| recorded.tasks.push(type_name.to_string()));
}

/// Records the source file that built a [`Routes`](crate::controller::Routes).
/// Does nothing outside `check_wiring`.
pub(crate) fn record_routes_file(file: &str) {
    wiring::record(|recorded| recorded.route_files.push(file.to_string()));
}

/// Flags configuration that is fine in development and harmful in production.
///
/// The checks skipped in production — the dependency audit, the `sea-orm-cli`
/// probe, the crates.io version lookup — are all about the machine you develop
/// on, and they have nothing to say about a server. Dropping them without
/// putting anything in their place left `doctor` doing *less* work in the one
/// environment where being wrong is expensive. These are the settings that make
/// a production app unreachable, wipe its data, or leak its internals.
#[must_use]
pub fn check_production_safety(config: &Config) -> Check {
    let mut problems = Vec::new();

    // Loopback inside a container or VM is unreachable from anywhere else, and
    // the symptom — connection refused through the proxy — points at the proxy.
    let binding = config.server.binding.as_str();
    if binding == "localhost" || binding == "127.0.0.1" || binding == "::1" {
        problems.push(format!(
            "server.binding is `{binding}`, which only accepts connections from the machine \
             itself. Use `0.0.0.0` to serve traffic from outside it."
        ));
    }

    if config.logger.pretty_backtrace {
        problems.push(
            "logger.pretty_backtrace sets RUST_BACKTRACE=1, which costs performance and puts \
             source paths into your logs."
                .to_string(),
        );
    }

    #[cfg(loco_any_db)]
    {
        if config.database.dangerously_truncate {
            problems
                .push("database.dangerously_truncate empties every table on startup.".to_string());
        }
        if config.database.dangerously_recreate {
            problems.push("database.dangerously_recreate drops the schema on startup.".to_string());
        }
    }

    if config
        .queue
        .as_ref()
        .is_some_and(QueueConfig::dangerously_flush)
    {
        problems.push("the queue is configured to flush all jobs on startup.".to_string());
    }

    #[cfg(feature = "auth_session")]
    {
        let secret = config
            .auth
            .as_ref()
            .and_then(|a| a.session.as_ref())
            .and_then(|s| s.secret.as_deref());
        if crate::auth::cookies::uses_default_secret(config) {
            problems.push(
                "auth.session.secret is not set, so session and OAuth cookies would be signed \
                 with the public development default (and are refused in production). Set it \
                 from the environment, e.g. `secret: {{ get_env(name=\"SESSION_SECRET\") }}`."
                    .to_string(),
            );
        } else if secret.is_some_and(|s| s.len() < 32) {
            problems.push(
                "auth.session.secret is shorter than 32 characters; use a long random value \
                 (`openssl rand -base64 64`)."
                    .to_string(),
            );
        }
    }

    if problems.is_empty() {
        Check {
            status: CheckStatus::Ok,
            message: "production settings: safe".to_string(),
            description: None,
        }
    } else {
        Check {
            status: CheckStatus::NotOk,
            message: "production settings: unsafe".to_string(),
            description: Some(problems.join("\n   ")),
        }
    }
}

/// Reports which `.env*` files config rendering read, and warns when `.env`
/// exists in production (it is skipped there unless `LOCO_DOTENV=1`) or is
/// not listed in the app's `.gitignore`.
///
/// `dir` is the app directory (where `.env` and `.gitignore` live).
#[must_use]
pub fn check_dotenv(dir: &std::path::Path, production: bool) -> Check {
    let loaded: Vec<String> = crate::env_vars::loaded()
        .map(|dotenv| {
            dotenv
                .files()
                .iter()
                .map(|file| {
                    file.file_name().map_or_else(
                        || file.display().to_string(),
                        |n| n.to_string_lossy().into(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    let mut problems = Vec::new();
    let dotenv_exists = dir.join(".env").is_file();
    if dotenv_exists && production {
        problems.push(
            ".env exists, but production reads only the real environment (set LOCO_DOTENV=1 to \
             read it anyway). Set these variables on the server instead."
                .to_string(),
        );
    }
    if dotenv_exists && !gitignores_dotenv(dir) {
        problems.push(
            ".env is not in .gitignore; it usually holds secrets. Add `.env` and \
             `.env.*.local` to .gitignore."
                .to_string(),
        );
    }

    let message = if loaded.is_empty() {
        ".env files: none loaded".to_string()
    } else {
        format!(".env files: loaded {}", loaded.join(", "))
    };
    Check {
        status: if problems.is_empty() {
            CheckStatus::Ok
        } else {
            CheckStatus::NotConfigure
        },
        message,
        description: (!problems.is_empty()).then(|| problems.join("\n   ")),
    }
}

/// Whether the app's `.gitignore` has a line that ignores `.env`.
fn gitignores_dotenv(dir: &std::path::Path) -> bool {
    std::fs::read_to_string(dir.join(".gitignore")).is_ok_and(|content| {
        content
            .lines()
            .map(str::trim)
            .any(|line| matches!(line, ".env" | "/.env" | ".env*" | "/.env*" | "*.env"))
    })
}

/// Checks "blessed" / major dependencies in a Loco app Cargo.toml, and
/// recommend to update.
/// Only if a dep exists, we check it against a min version
/// # Errors
/// Returns error if fails
pub fn check_deps() -> Result<Check> {
    let crate_statuses =
        depcheck::check_crate_versions("Cargo.lock", get_min_dep_versions().clone())?;
    let mut report = String::new();
    let _ = write!(report, "Dependencies");
    let mut all_ok = true;

    for status in &crate_statuses {
        if let depcheck::VersionStatus::Invalid {
            version,
            min_version,
        } = &status.status
        {
            let _ = writeln!(
                report,
                "     {}: version {} does not meet minimum version {}",
                status.crate_name.yellow(),
                version.red(),
                min_version.green()
            );

            all_ok = false;
        }
    }
    Ok(Check {
        status: if all_ok {
            CheckStatus::Ok
        } else {
            CheckStatus::NotOk
        },
        message: report,
        description: None,
    })
}

/// Checks the database connection.
#[cfg(feature = "with-db")]
pub async fn check_db(config: &crate::config::Database) -> Check {
    let db_connection_failed = "DB connection: fails";
    let db_connection_success = "DB connection: success";
    match crate::db::connect(config).await {
        Ok(conn) => match conn.ping().await {
            Ok(()) => match crate::db::verify_access(&conn).await {
                Ok(()) => Check {
                    status: CheckStatus::Ok,
                    message: db_connection_success.to_string(),
                    description: None,
                },
                Err(err) => Check {
                    status: CheckStatus::NotOk,
                    message: db_connection_failed.to_string(),
                    description: Some(err.to_string()),
                },
            },
            Err(err) => Check {
                status: CheckStatus::NotOk,
                message: db_connection_failed.to_string(),
                description: Some(err.to_string()),
            },
        },
        Err(err) => Check {
            status: CheckStatus::NotOk,
            message: db_connection_failed.to_string(),
            description: Some(err.to_string()),
        },
    }
}

/// Checks the database connection.
#[cfg(loco_orm_db)]
pub async fn check_db(config: &crate::config::Database) -> Check {
    let db_connection_failed = "DB connection: fails";
    let db_connection_success = "DB connection: success";
    let outcome = match crate::db::connect(config, &crate::clock::Clock::system()).await {
        Ok(db) => db.ping().await.map_err(crate::Error::from),
        Err(err) => Err(err),
    };
    match outcome {
        Ok(()) => Check {
            status: CheckStatus::Ok,
            message: db_connection_success.to_string(),
            description: None,
        },
        Err(err) => Check {
            status: CheckStatus::NotOk,
            message: db_connection_failed.to_string(),
            description: Some(err.to_string()),
        },
    }
}

/// Checks the Redis connection.
pub async fn check_queue(config: &Config) -> Check {
    match bgworker::create_queue_provider(config).await {
        Ok(Some(queue)) => match queue.ping().await {
            Ok(()) => Check {
                status: CheckStatus::Ok,
                message: format!("{}: {}", queue.describe(), QUEUE_CONN_OK),
                description: None,
            },
            Err(err) => Check {
                status: CheckStatus::NotOk,
                message: format!("{}: {}", queue.describe(), QUEUE_CONN_FAILED),
                description: Some(err.to_string()),
            },
        },
        _ => Check {
            status: CheckStatus::NotConfigure,
            message: QUEUE_NOT_CONFIGURED.to_string(),
            description: None,
        },
    }
}

/// Checks the presence and version of `SeaORM` CLI.
/// # Panics
/// On illegal regex
/// # Errors
/// Fails when cannot check version
pub fn check_seaorm_cli() -> Result<Check> {
    match Command::new("sea-orm-cli").arg("--version").output() {
        Ok(out) => {
            let input = String::from_utf8_lossy(&out.stdout);
            // Extract the version from the input string
            let re = Regex::new(r"(\d+\.\d+\.\d+)").unwrap();

            let version_str = re
                .captures(&input)
                .and_then(|caps| caps.get(0))
                .map(|m| m.as_str())
                .ok_or("SeaORM CLI version not found")
                .map_err(Box::from)?;

            // Parse the extracted version using semver
            let version = Version::parse(version_str).map_err(Box::from)?;

            // Parse the minimum version for comparison
            let min_version = Version::parse(MIN_SEAORMCLI_VER).map_err(Box::from)?;

            // Compare the extracted version with the minimum version
            if version >= min_version {
                Ok(Check {
                    status: CheckStatus::Ok,
                    message: SEAORM_INSTALLED.to_string(),
                    description: None,
                })
            } else {
                Ok(Check {
                    status: CheckStatus::NotOk,
                    message: format!(
                        "SeaORM CLI minimal version is `{min_version}` (you have `{version}`). \
                         Run `cargo install sea-orm-cli` to update."
                    ),
                    description: Some(SEAORM_NOT_FIX.to_string()),
                })
            }
        }
        Err(_) => Ok(Check {
            status: CheckStatus::NotOk,
            message: SEAORM_NOT_INSTALLED.to_string(),
            description: Some(SEAORM_NOT_FIX.to_string()),
        }),
    }
}

/// Check for the latest Loco version
///
/// # Errors
///
/// This function will return an error if it fails
pub fn check_published_loco_version() -> Result<Check> {
    let compiled_version = env!("CARGO_PKG_VERSION");
    match check_cratesio_version("loco-rs", compiled_version) {
        Ok(Some(v)) => Ok(Check {
            status: CheckStatus::NotOk,
            message: format!("Loco version: `{compiled_version}`, latest version: `{v}`"),
            description: Some("It is recommended to upgrade your main Loco version.".to_string()),
        }),
        Ok(None) => Ok(Check {
            status: CheckStatus::Ok,
            message: "Loco version: latest".to_string(),
            description: None,
        }),
        Err(e) => Ok(Check {
            status: CheckStatus::NotOk,
            message: format!("Checking Loco version failed: {e}"),
            description: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::{check_production_safety, CheckStatus};
    use crate::config::Config;

    /// A production config with nothing wrong with it.
    fn config(overrides: &str) -> Config {
        let base = format!(
            "
logger:
  enable: true
  pretty_backtrace: false
  level: info
  format: json
server:
  port: 5150
  binding: 0.0.0.0
  host: https://example.com
  middlewares: {{}}
database:
  uri: sqlite://app.sqlite?mode=rwc
  enable_logging: false
  connect_timeout: 500
  idle_timeout: 500
  min_connections: 1
  max_connections: 10
  auto_migrate: true
  dangerously_truncate: false
  dangerously_recreate: false
auth:
  session:
    secret: a-long-random-production-secret-0123456789abcdef
{overrides}"
        );
        serde_yaml::from_str(&base).expect("test config parses")
    }

    #[test]
    fn a_sound_production_config_passes() {
        assert_eq!(check_production_safety(&config("")).status, CheckStatus::Ok);
    }

    /// The failure the deploy guide's "all green" used to hide: an app bound to
    /// loopback answers on the host and refuses every connection from outside it.
    #[test]
    fn a_loopback_binding_is_reported() {
        for binding in ["localhost", "127.0.0.1", "::1"] {
            let mut cfg = config("");
            cfg.server.binding = binding.to_string();
            let check = check_production_safety(&cfg);
            assert_eq!(
                check.status,
                CheckStatus::NotOk,
                "`{binding}` should be reported as unreachable from outside the host"
            );
            assert!(check.description.unwrap().contains("0.0.0.0"));
        }
    }

    #[test]
    fn destructive_database_flags_are_reported() {
        let mut cfg = config("");
        cfg.database.dangerously_truncate = true;
        let check = check_production_safety(&cfg);
        assert_eq!(check.status, CheckStatus::NotOk);
        assert!(check.description.unwrap().contains("empties every table"));

        let mut cfg = config("");
        cfg.database.dangerously_recreate = true;
        assert_eq!(check_production_safety(&cfg).status, CheckStatus::NotOk);
    }

    #[test]
    fn pretty_backtrace_is_reported() {
        let mut cfg = config("");
        cfg.logger.pretty_backtrace = true;
        let check = check_production_safety(&cfg);
        assert_eq!(check.status, CheckStatus::NotOk);
        assert!(check.description.unwrap().contains("RUST_BACKTRACE"));
    }

    /// Every problem is reported at once, so a deploy is not a sequence of
    /// one-at-a-time discoveries.
    #[test]
    fn all_problems_are_reported_together() {
        let mut cfg = config("");
        cfg.server.binding = "localhost".to_string();
        cfg.logger.pretty_backtrace = true;
        cfg.database.dangerously_truncate = true;

        let description = check_production_safety(&cfg)
            .description
            .expect("problems are described");
        assert_eq!(description.lines().count(), 3, "got:\n{description}");
    }

    #[cfg(feature = "auth_session")]
    #[test]
    fn a_missing_short_or_default_session_secret_is_reported() {
        use crate::config::DEV_SESSION_SECRET;

        let with_secret = |secret: Option<&str>| {
            let mut cfg = config("");
            cfg.auth.as_mut().unwrap().session.as_mut().unwrap().secret =
                secret.map(str::to_string);
            check_production_safety(&cfg)
        };

        for secret in [None, Some(""), Some(DEV_SESSION_SECRET)] {
            let check = with_secret(secret);
            assert_eq!(check.status, CheckStatus::NotOk, "{secret:?}");
            assert!(check
                .description
                .unwrap()
                .contains("auth.session.secret is not set"));
        }
        let check = with_secret(Some("short"));
        assert_eq!(check.status, CheckStatus::NotOk);
        assert!(check.description.unwrap().contains("shorter than 32"));

        let mut cfg = config("");
        cfg.auth = None;
        assert_eq!(check_production_safety(&cfg).status, CheckStatus::NotOk);
    }

    fn dotenv_dir(name: &str, gitignore: Option<&str>) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("loco-doctor-dotenv-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".env"), "A=1\n").unwrap();
        match gitignore {
            Some(content) => std::fs::write(dir.join(".gitignore"), content).unwrap(),
            None => {
                let _ = std::fs::remove_file(dir.join(".gitignore"));
            }
        }
        dir
    }

    #[test]
    fn dotenv_gitignored_in_development_is_ok() {
        let dir = dotenv_dir("ok", Some("target/\n.env\n.env.*.local\n"));
        let check = super::check_dotenv(&dir, false);
        assert_eq!(check.status, CheckStatus::Ok, "{check}");
    }

    #[test]
    fn dotenv_not_gitignored_warns() {
        let dir = dotenv_dir("not-ignored", Some("target/\n"));
        let check = super::check_dotenv(&dir, false);
        assert_eq!(check.status, CheckStatus::NotConfigure);
        assert!(check.description.unwrap_or_default().contains(".gitignore"));
    }

    #[test]
    fn dotenv_in_production_warns() {
        let dir = dotenv_dir("production", Some(".env\n"));
        let check = super::check_dotenv(&dir, true);
        assert_eq!(check.status, CheckStatus::NotConfigure);
        assert!(check
            .description
            .unwrap_or_default()
            .contains("LOCO_DOTENV"));
    }
}
