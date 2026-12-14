//! Defines configurable application settings.

use std::env;

use heck::ToSnakeCase;
#[allow(unused_imports)]
use rhai::{CustomType, Dynamic, EvalAltResult, Position, TypeBuilder};
use serde::{Deserialize, Serialize};

use crate::{
    wizard::{self, AssetsOption, BackgroundOption, DBOption},
    LOCO_VERSION, OS,
};

/// Represents general application settings.
#[derive(Serialize, Deserialize, Clone, Debug, CustomType)]
pub struct Settings {
    pub package_name: String,
    pub module_name: String,
    pub db: Option<Db>,
    pub background: Option<Background>,
    pub asset: Option<Asset>,
    pub auth: bool,
    pub mailer: bool,
    pub initializers: Option<Initializers>,
    pub features: Features,
    pub loco_version_text: String,
    pub os: OS,
}

impl From<DBOption> for Option<Db> {
    fn from(db_option: DBOption) -> Self {
        match db_option {
            DBOption::None => None,
            _ => Some(Db {
                kind: db_option.clone(),
                endpoint: db_option.endpoint_config().to_string(),
            }),
        }
    }
}

impl From<BackgroundOption> for Option<Background> {
    fn from(bg: BackgroundOption) -> Self {
        let (mode, queue_kind) = match bg {
            BackgroundOption::Async => ("BackgroundAsync", ""),
            BackgroundOption::QueueRedis => ("BackgroundQueue", "Redis"),
            BackgroundOption::QueuePostgres => ("BackgroundQueue", "Postgres"),
            BackgroundOption::QueueSqlite => ("BackgroundQueue", "Sqlite"),
            BackgroundOption::Blocking => ("ForegroundBlocking", ""),
        };
        Some(Background {
            mode: mode.to_string(),
            queue_kind: queue_kind.to_string(),
        })
    }
}

impl From<AssetsOption> for Option<Asset> {
    fn from(asset: AssetsOption) -> Self {
        match asset {
            AssetsOption::None => None,
            _ => Some(Asset { kind: asset }),
        }
    }
}

impl Settings {
    /// Creates a new [`Settings`] instance based on prompt selections.
    #[must_use]
    pub fn from_wizard(package_name: &str, prompt_selection: &wizard::Selections, os: OS) -> Self {
        let mut features = match prompt_selection.db {
            DBOption::Sqlite => Features::defaults_without("db-postgres"),
            DBOption::Postgres => {
                let mut features = Features::defaults_without("db-sqlite");
                if POSTGRES_NEEDS_SQLITE_DRIVER {
                    features.add("db-sqlite");
                }
                features
            }
            DBOption::None => Features::disable_features(),
        };

        match prompt_selection.background {
            BackgroundOption::QueueRedis => features.add("worker_redis"),
            BackgroundOption::QueuePostgres => {
                features.add("worker");
                features.add("db-postgres");
            }
            BackgroundOption::QueueSqlite => {
                features.add("worker");
                features.add("db-sqlite");
            }
            BackgroundOption::Async | BackgroundOption::Blocking => {}
        }

        Self {
            package_name: package_name.to_string(),
            module_name: package_name.to_snake_case(),
            auth: prompt_selection.db.enable(),
            mailer: prompt_selection.db.enable(),
            db: prompt_selection.db.clone().into(),
            background: prompt_selection.background.clone().into(),
            asset: prompt_selection.asset.clone().into(),
            initializers: if prompt_selection.asset == AssetsOption::Serverside {
                Some(Initializers { view_engine: true })
            } else {
                None
            },
            features,
            loco_version_text: get_loco_version_text(),
            os,
        }
    }

    /// Creates a new [`Settings`] instance based on prompt selections, with a
    /// guard against invalid combinations (e.g. embedding assets into the
    /// binary for a clientside app, which has no `assets/` dir to embed).
    ///
    /// # Errors
    /// when `embedded` is requested together with a clientside asset
    /// configuration.
    pub fn from_wizard_checked(
        name: &str,
        sel: &wizard::Selections,
        os: OS,
        embedded: bool,
    ) -> crate::Result<Self> {
        if embedded && sel.asset == AssetsOption::Clientside {
            return Err(crate::Error::msg(
                "embedded_assets cannot be combined with a clientside app (no assets/ dir to \
                 embed)",
            ));
        }
        let mut s = Self::from_wizard(name, sel, os);
        if embedded {
            s.features.names.push("embedded_assets".to_string());
        }
        Ok(s)
    }
}
impl Default for Settings {
    fn default() -> Self {
        #[allow(clippy::default_trait_access)]
        Self {
            package_name: Default::default(),
            module_name: Default::default(),
            db: Default::default(),
            background: Default::default(),
            asset: Default::default(),
            auth: Default::default(),
            mailer: Default::default(),
            initializers: Default::default(),
            features: Default::default(),
            loco_version_text: get_loco_version_text(),
            os: Default::default(),
        }
    }
}

fn get_loco_version_text() -> String {
    env::var("LOCO_DEV_MODE_PATH").map_or_else(
        |_| format!(r#"version = "{LOCO_VERSION}""#),
        |path| {
            let path = path.replace('\\', "/");
            format!(r#"version="*", path="{path}""#)
        },
    )
}

/// Database configuration settings.
#[derive(Serialize, Deserialize, Clone, Debug, Default, CustomType)]
pub struct Db {
    pub kind: DBOption,
    pub endpoint: String,
}

/// Background processing configuration.
#[derive(Serialize, Deserialize, Clone, Debug, Default, CustomType)]
pub struct Background {
    /// The `workers.mode` value (`BackgroundAsync`, `BackgroundQueue`, or
    /// `ForegroundBlocking`).
    pub mode: String,
    /// The `queue.kind` value (`Redis`, `Postgres`, `Sqlite`), or empty when
    /// no queue backend is used.
    pub queue_kind: String,
}

/// Asset configuration settings.
#[derive(Serialize, Deserialize, Clone, Debug, Default, CustomType)]
pub struct Asset {
    pub kind: AssetsOption,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, CustomType)]
pub struct Initializers {
    pub view_engine: bool,
}

/// Feature configuration, allowing toggling of optional features.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Features {
    pub default_features: bool,
    pub names: Vec<String>,
}

impl Default for Features {
    fn default() -> Self {
        Self {
            default_features: true,
            names: vec![],
        }
    }
}

impl Features {
    /// Disables default features, keeping the ones every generated app uses:
    /// the `cargo loco` CLI, `cargo loco generate`, and the `compression`
    /// middleware with the same codecs the default feature set ships, and the
    /// zero-dependency in-memory cache that `config/*.yaml` selects.
    #[must_use]
    pub fn disable_features() -> Self {
        Self {
            default_features: false,
            names: vec![
                "cli".to_string(),
                "generators".to_string(),
                "compression".to_string(),
                "cache_inmem".to_string(),
            ],
        }
    }

    /// `loco-rs`'s default features minus one database driver, spelled out,
    /// with the ORM feature in place of the legacy `with-db` one.
    /// An app that kept the defaults would compile the driver it does not use
    /// (`libsqlite3-sys` for Postgres, `sqlx-postgres` for SQLite).
    #[must_use]
    pub fn defaults_without(driver: &str) -> Self {
        Self {
            default_features: false,
            names: LOCO_DEFAULT_FEATURES
                .iter()
                .filter(|name| **name != driver)
                .map(|name| {
                    if *name == LEGACY_DB_FEATURE {
                        ORM_FEATURE.to_string()
                    } else {
                        (*name).to_string()
                    }
                })
                .collect(),
        }
    }

    /// Adds a feature name unless it is already listed.
    pub fn add(&mut self, name: &str) {
        if !self.names.iter().any(|n| n == name) {
            self.names.push(name.to_string());
        }
    }
}

/// The `loco-rs` feature that turns the database layer on in a generated app
/// (loco-orm). This is the one place a rename in `loco-rs` has to be followed.
pub const ORM_FEATURE: &str = "orm";

/// loco-orm does not compile without its `sqlite` feature today
/// (`loco-orm/src/driver/mod.rs` calls `sqlite::is_in_memory` unconditionally),
/// so Postgres apps keep `db-sqlite` on. Set to `false` once loco-orm builds
/// Postgres-only; the test `postgres_app_does_not_compile_sqlite` follows it.
pub const POSTGRES_NEEDS_SQLITE_DRIVER: bool = true;

/// The feature `ORM_FEATURE` replaces in `LOCO_DEFAULT_FEATURES` (SeaORM-based).
const LEGACY_DB_FEATURE: &str = "with-db";

/// Must match `[features] default` in the `loco-rs` `Cargo.toml`. A test
/// reads that file and fails when the two drift.
pub const LOCO_DEFAULT_FEATURES: &[&str] = &[
    "auth",
    "cli",
    "with-db",
    "cache_inmem",
    "worker",
    "db-sqlite",
    "db-postgres",
    "compression",
    "generators",
    "mailer",
];
