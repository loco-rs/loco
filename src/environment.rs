//! Defines the application environment.
//! By given the environment you can also load the application configuration
//!
//! # Example:
//!
//! ```rust
//! use std::str::FromStr;
//! use loco_rs::environment::Environment;
//!
//! pub fn load(environment: &str) {
//!  let environment = Environment::from_str(environment).unwrap_or(Environment::Any(environment.to_string()));
//!  let config = environment.load().expect("failed to load environment");
//! }
//! ```
use super::config::Config;
use crate::{env_vars, Result};
use serde::{Deserialize, Serialize};
use serde_variant::to_variant_name;
use std::{path::Path, str::FromStr};

pub const DEFAULT_ENVIRONMENT: &str = "development";

impl From<String> for Environment {
    fn from(env: String) -> Self {
        Self::from_str(&env).unwrap_or(Self::Any(env))
    }
}

/// The environment name from `LOCO_ENV`, `RAILS_ENV`, `RACK_ENV` or
/// `NODE_ENV`.
///
/// Read in that order, falling back to `development`. All four are checked in
/// the real process environment first, so a real `RAILS_ENV` beats a `.env`
/// `LOCO_ENV`. Only then is the base `.env` file consulted (only the base one:
/// the env-specific files cannot be chosen before the environment is known).
#[must_use]
pub fn resolve_from_env() -> String {
    resolve_with(|n| std::env::var(n).ok(), env_vars::base_file_var)
}

fn resolve_with(
    real: impl Fn(&str) -> Option<String>,
    file: impl Fn(&str) -> Option<String>,
) -> String {
    const NAMES: [&str; 4] = [
        env_vars::LOCO_ENV,
        env_vars::RAILS_ENV,
        env_vars::RACK_ENV,
        env_vars::NODE_ENV,
    ];
    NAMES
        .iter()
        .find_map(|n| real(n))
        .or_else(|| NAMES.iter().find_map(|n| file(n)))
        .unwrap_or_else(|| DEFAULT_ENVIRONMENT.to_string())
}

/// Application environment
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub enum Environment {
    #[serde(rename = "production")]
    Production,
    #[serde(rename = "development")]
    Development,
    #[serde(rename = "test")]
    Test,
    Any(String),
}

impl Environment {
    /// Load environment variables from local configuration
    ///
    /// # Errors
    ///
    /// Returns error if an error occurs during loading
    /// configuration file an parse into [`Config`] struct.
    pub fn load(&self) -> Result<Config> {
        // Before `LOCO_CONFIG_FOLDER` is read, so it can live in `.env` too.
        env_vars::load_dotenv(&self.to_string());
        env_vars::var(env_vars::CONFIG_FOLDER).map_or_else(
            || Config::new(self),
            |config_folder| self.load_from_folder(Path::new(&config_folder)),
        )
    }

    /// The config folder: `LOCO_CONFIG_FOLDER`, else `config`. Reads `.env*`
    /// first, as [`Environment::load`] does, so both find the same folder.
    #[cfg(feature = "cli")]
    pub(crate) fn config_folder(&self) -> std::path::PathBuf {
        env_vars::load_dotenv(&self.to_string());
        env_vars::var(env_vars::CONFIG_FOLDER).map_or_else(
            || std::path::PathBuf::from("config"),
            std::path::PathBuf::from,
        )
    }

    /// Load environment variables from the given config path
    ///
    /// # Errors
    ///
    /// Returns error if an error occurs during loading
    /// configuration file an parse into [`Config`] struct.
    pub fn load_from_folder(&self, path: &Path) -> Result<Config> {
        Config::from_folder(self, path)
    }
}

impl std::fmt::Display for Environment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Any(s) => s.fmt(f),
            _ => to_variant_name(self).expect("only enum supported").fmt(f),
        }
    }
}

impl FromStr for Environment {
    type Err = &'static str;

    fn from_str(input: &str) -> std::result::Result<Self, Self::Err> {
        match input {
            "production" => Ok(Self::Production),
            "development" => Ok(Self::Development),
            "test" => Ok(Self::Test),
            s => Ok(Self::Any(s.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_development() {
        assert_eq!(resolve_with(|_| None, |_| None), "development");
        assert_eq!(
            resolve_with(
                |n| (n == env_vars::LOCO_ENV).then(|| "custom".to_string()),
                |_| None
            ),
            "custom"
        );
    }

    #[test]
    fn real_env_beats_dotenv_across_names() {
        let real = |n: &str| (n == env_vars::RAILS_ENV).then(|| "production".to_string());
        let file = |n: &str| (n == env_vars::LOCO_ENV).then(|| "development".to_string());
        assert_eq!(resolve_with(real, file), "production");
        assert_eq!(resolve_with(|_| None, file), "development");
        assert_eq!(resolve_with(|_| None, |_| None), "development");
    }

    #[test]
    fn rack_env_counts_after_rails_env() {
        let rack = |n: &str| (n == env_vars::RACK_ENV).then(|| "test".to_string());
        assert_eq!(resolve_with(rack, |_| None), "test");
        let both = |n: &str| match n {
            env_vars::RAILS_ENV => Some("production".to_string()),
            env_vars::RACK_ENV => Some("test".to_string()),
            _ => None,
        };
        assert_eq!(resolve_with(both, |_| None), "production");
    }

    #[test]
    fn test_display() {
        assert_eq!("production", Environment::Production.to_string());
        assert_eq!("custom", Environment::Any("custom".to_string()).to_string());
    }

    #[test]
    fn test_into() {
        let e: Environment = "production".to_string().into();
        assert_eq!(e, Environment::Production);
        let e: Environment = "custom".to_string().into();
        assert_eq!(e, Environment::Any("custom".to_string()));
    }
}
