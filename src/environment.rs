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

/// The environment name from `LOCO_ENV`, `RAILS_ENV` or `NODE_ENV`.
///
/// Read in that order, falling back to `development`. Each is read from the real
/// environment first, then from the base `.env` file (only the base one: the
/// env-specific files cannot be chosen before the environment is known).
#[must_use]
pub fn resolve_from_env() -> String {
    env_vars::base_var(env_vars::LOCO_ENV)
        .or_else(|| env_vars::base_var(env_vars::RAILS_ENV))
        .or_else(|| env_vars::base_var(env_vars::NODE_ENV))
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
    use std::env;

    use serial_test::serial;

    use super::*;
    #[test]
    #[serial]
    fn test_resolve_env() {
        let original = env::var("LOCO_ENV");

        // SAFETY: test-local env setup; no other thread reads the environment during this test.
        unsafe { env::remove_var(env_vars::LOCO_ENV) };
        // SAFETY: test-local env setup; no other thread reads the environment during this test.
        unsafe { env::remove_var(env_vars::RAILS_ENV) };
        // SAFETY: test-local env setup; no other thread reads the environment during this test.
        unsafe { env::remove_var(env_vars::NODE_ENV) };
        assert_eq!(resolve_from_env(), "development");
        // SAFETY: test-local env setup; no other thread reads the environment during this test.
        unsafe { env::set_var(env_vars::LOCO_ENV, "custom") };
        assert_eq!(resolve_from_env(), "custom");

        if let Ok(v) = original {
            // SAFETY: test-local env setup; no other thread reads the environment during this test.
            unsafe { env::set_var(env_vars::LOCO_ENV, v) };
        }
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
