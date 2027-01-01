//! The environment variable names Loco reads, in one place so a key is never
//! spelled out twice, and the `.env` overlay config rendering reads through.
//!
//! # `.env` files
//!
//! Outside production, Loco reads `.env`, `.env.{env}` and `.env.{env}.local`
//! from the current directory at boot (later files win) into a private
//! overlay. Config rendering (`get_env` in `config/*.yaml`) looks a name up in
//! the real process environment first and falls back to the overlay, so the
//! real environment always wins. In production the files are skipped unless
//! `LOCO_DOTENV=1` is set in the real environment.
//!
//! The files are deliberately **not** written into the process environment:
//! `std::env::set_var` is `unsafe` in edition 2024 and racy once the tokio
//! runtime has started threads. App code reads settings from config, never
//! from `std::env::var`, so it sees `.env` values the same way.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[cfg(loco_db)]
/// The key for `PostgreSQL` database options environment variable.
pub const POSTGRES_DB_OPTIONS: &str = "LOCO_POSTGRES_DB_OPTIONS";
#[cfg(loco_db)]
/// Set to run a command that destroys data without asking for which environment
/// the database was made (Rails' name for it).
pub const DISABLE_ENVIRONMENT_CHECK: &str = "DISABLE_DATABASE_ENVIRONMENT_CHECK";
/// The key for the application's environment (e.g., development, production).
pub const LOCO_ENV: &str = "LOCO_ENV";
/// The key for the application's environment (e.g., development, production).
pub const RAILS_ENV: &str = "RAILS_ENV";
/// The key for the application's environment (e.g., development, production).
pub const RACK_ENV: &str = "RACK_ENV";
/// The key for the application's environment (e.g., development, production).
pub const NODE_ENV: &str = "NODE_ENV";
// The key for the application environment configuration
pub const CONFIG_FOLDER: &str = "LOCO_CONFIG_FOLDER";
// The key for the scheduler configuration
pub const SCHEDULER_CONFIG: &str = "SCHEDULER_CONFIG";
/// The key for the data folder path
pub const LOCO_DATA_FOLDER_ENV: &str = "LOCO_DATA";
/// Set to `1` in the real environment to read `.env*` files in production.
pub const LOCO_DOTENV: &str = "LOCO_DOTENV";
/// Who runs a production write command, for its audit record.
pub const ACTOR: &str = "LOCO_ACTOR";
#[cfg(feature = "cli")]
/// The audit file, instead of `log/audit.jsonl`.
pub const AUDIT_LOG: &str = "LOCO_AUDIT_LOG";
#[cfg(feature = "console")]
/// Set by `reload()` for the console it starts: a line was refused before.
pub const CONSOLE_REFUSED: &str = "LOCO_CONSOLE_REFUSED";

/// The environment in which `.env*` files are skipped by default.
const PRODUCTION: &str = "production";

/// The values read from `.env*` files, and which files they came from.
///
/// `Debug` lists the variable names only: values are often secrets.
#[derive(Default)]
pub struct Dotenv {
    vars: HashMap<String, String>,
    files: Vec<PathBuf>,
}

impl std::fmt::Debug for Dotenv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut keys: Vec<&String> = self.vars.keys().collect();
        keys.sort();
        f.debug_struct("Dotenv")
            .field("keys", &keys)
            .field("files", &self.files)
            .finish()
    }
}

impl Dotenv {
    /// Looks `name` up: the real environment first, then the files.
    fn lookup(&self, name: &str) -> Option<String> {
        self.lookup_with(name, |n| std::env::var(n).ok())
    }

    /// [`Self::lookup`] with the real environment injected, so tests need not
    /// mutate the process environment.
    fn lookup_with(&self, name: &str, real: impl Fn(&str) -> Option<String>) -> Option<String> {
        real(name).or_else(|| self.vars.get(name).cloned())
    }

    /// The `.env*` files that were read, in the order they were applied.
    pub(crate) fn files(&self) -> &[PathBuf] {
        &self.files
    }
}

static DOTENV: OnceLock<Dotenv> = OnceLock::new();

/// Reads an environment variable: the real process environment first, then
/// the `.env` overlay loaded by [`load_dotenv`].
pub fn var(name: &str) -> Option<String> {
    DOTENV
        .get()
        .map_or_else(|| std::env::var(name).ok(), |dotenv| dotenv.lookup(name))
}

/// Loads the `.env*` overlay for `env` from the current directory.
///
/// The overlay lives in a [`OnceLock`]: only the first call in a process does
/// anything, and later calls (for another environment, or after the directory
/// changed) are silently ignored. Config is loaded for one environment per
/// process; tests that need another overlay use [`load_dotenv_from`].
pub fn load_dotenv(env: &str) {
    DOTENV.get_or_init(|| {
        let allow_production = std::env::var(LOCO_DOTENV).as_deref() == Ok("1");
        let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        load_dotenv_from(&dir, env, allow_production)
    });
}

/// The overlay as loaded, or `None` if [`load_dotenv`] has not run yet.
pub fn loaded() -> Option<&'static Dotenv> {
    DOTENV.get()
}

/// Reads `name` from the base `.env` file only, for choosing the environment
/// itself (`LOCO_ENV` and friends). The environment is not known yet, so the
/// env-specific files cannot be consulted, and nothing is cached. The real
/// environment is *not* consulted here: callers check every real variable
/// before any file value, see `environment::resolve_from_env`.
pub fn base_file_var(name: &str) -> Option<String> {
    let dir = std::env::current_dir().ok()?;
    read_file(&dir.join(".env"))?.remove(name)
}

/// Builds the overlay from `dir` without touching the process-wide one, so
/// tests can run side by side.
pub fn load_dotenv_from(dir: &Path, env: &str, allow_production: bool) -> Dotenv {
    let mut dotenv = Dotenv::default();
    if env == PRODUCTION && !allow_production {
        return dotenv;
    }
    for name in [
        ".env".to_string(),
        format!(".env.{env}"),
        format!(".env.{env}.local"),
    ] {
        let path = dir.join(name);
        if let Some(vars) = read_file(&path) {
            dotenv.vars.extend(vars);
            dotenv.files.push(path);
        }
    }
    dotenv
}

/// Parses one `.env` file. `None` when it does not exist; a malformed file is
/// reported on stderr (no logger exists yet at config load) and skipped from
/// the bad line on.
fn read_file(path: &Path) -> Option<HashMap<String, String>> {
    if !path.is_file() {
        return None;
    }
    let iter = match dotenvy::from_path_iter(path) {
        Ok(iter) => iter,
        Err(err) => {
            warn(path, None, &err);
            return None;
        }
    };
    let mut vars = HashMap::new();
    for (index, item) in iter.enumerate() {
        match item {
            Ok((key, value)) => {
                vars.insert(key, value);
            }
            Err(err) => {
                warn(path, Some(index + 1), &err);
                break;
            }
        }
    }
    Some(vars)
}

/// Reports a read failure by path and entry index only: dotenvy's error text
/// embeds the offending line, which may be a secret.
fn warn(path: &Path, entry: Option<usize>, err: &dotenvy::Error) {
    use std::io::Write;
    let reason = match err {
        dotenvy::Error::LineParse(..) => "malformed line",
        dotenvy::Error::Io(_) => "I/O error",
        dotenvy::Error::EnvVar(_) => "variable substitution failed",
        _ => "unreadable",
    };
    let at = entry.map_or_else(String::new, |n| format!(" (entry {n})"));
    let _ = writeln!(
        std::io::stderr(),
        "warning: could not read {}{at}: {reason}; the rest of the file is skipped",
        path.display()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, content: &str) {
        std::fs::write(dir.join(name), content).expect("write .env file");
    }

    #[test]
    fn debug_does_not_print_values() {
        let dir = tempdir("debug");
        write(&dir, ".env", "LOCO_DOTENV_TEST_SECRET=hunter2\n");
        let dotenv = load_dotenv_from(&dir, "development", false);
        let shown = format!("{dotenv:?}");
        assert!(shown.contains("LOCO_DOTENV_TEST_SECRET"));
        assert!(!shown.contains("hunter2"));
    }

    fn tempdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "loco-dotenv-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn real_env_beats_dotenv() {
        let dir = tempdir("real-wins");
        write(&dir, ".env", "LOCO_DOTENV_TEST_REAL_WINS=from-file\n");
        let dotenv = load_dotenv_from(&dir, "development", false);
        assert_eq!(
            dotenv
                .lookup_with("LOCO_DOTENV_TEST_REAL_WINS", |_| Some("from-env".into()))
                .as_deref(),
            Some("from-env")
        );
        assert_eq!(
            dotenv
                .lookup_with("LOCO_DOTENV_TEST_REAL_WINS", |_| None)
                .as_deref(),
            Some("from-file")
        );
    }

    #[test]
    fn env_specific_files_override_the_base_file() {
        let dir = tempdir("layering");
        write(
            &dir,
            ".env",
            "LOCO_DOTENV_TEST_A=base\nLOCO_DOTENV_TEST_B=base\nLOCO_DOTENV_TEST_C=base\n",
        );
        write(
            &dir,
            ".env.development",
            "LOCO_DOTENV_TEST_B=dev\nLOCO_DOTENV_TEST_C=dev\n",
        );
        write(&dir, ".env.development.local", "LOCO_DOTENV_TEST_C=local\n");
        write(&dir, ".env.test", "LOCO_DOTENV_TEST_A=test\n");

        let dotenv = load_dotenv_from(&dir, "development", false);
        assert_eq!(dotenv.lookup("LOCO_DOTENV_TEST_A").as_deref(), Some("base"));
        assert_eq!(dotenv.lookup("LOCO_DOTENV_TEST_B").as_deref(), Some("dev"));
        assert_eq!(
            dotenv.lookup("LOCO_DOTENV_TEST_C").as_deref(),
            Some("local")
        );
        assert_eq!(dotenv.files().len(), 3);
    }

    #[test]
    fn production_skips_dotenv_unless_forced() {
        let dir = tempdir("production");
        write(&dir, ".env", "LOCO_DOTENV_TEST_PROD=yes\n");

        let skipped = load_dotenv_from(&dir, "production", false);
        assert_eq!(skipped.lookup("LOCO_DOTENV_TEST_PROD"), None);
        assert!(skipped.files().is_empty());

        let forced = load_dotenv_from(&dir, "production", true);
        assert_eq!(
            forced.lookup("LOCO_DOTENV_TEST_PROD").as_deref(),
            Some("yes")
        );
    }

    #[test]
    fn parses_quotes_comments_and_export() {
        let dir = tempdir("syntax");
        write(
            &dir,
            ".env",
            "# a comment\n\
             export LOCO_DOTENV_TEST_EXPORT=exported\n\
             LOCO_DOTENV_TEST_DOUBLE=\"two words\"\n\
             LOCO_DOTENV_TEST_SINGLE='single quoted'\n\
             LOCO_DOTENV_TEST_HASH=\"a # not a comment\"\n",
        );
        let dotenv = load_dotenv_from(&dir, "development", false);
        assert_eq!(
            dotenv.lookup("LOCO_DOTENV_TEST_EXPORT").as_deref(),
            Some("exported")
        );
        assert_eq!(
            dotenv.lookup("LOCO_DOTENV_TEST_DOUBLE").as_deref(),
            Some("two words")
        );
        assert_eq!(
            dotenv.lookup("LOCO_DOTENV_TEST_HASH").as_deref(),
            Some("a # not a comment")
        );
        assert_eq!(
            dotenv.lookup("LOCO_DOTENV_TEST_SINGLE").as_deref(),
            Some("single quoted")
        );
    }
}
