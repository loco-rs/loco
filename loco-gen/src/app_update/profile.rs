//! What `loco new` was asked when the app was made, read back from the app.

use std::{fs, path::Path};

use super::template::{Asset, Background, Db, Features, Initializers, Settings, LOCO_VERSION};
use crate::{Error, Result};

fn message(text: impl Into<String>) -> Error {
    Error::Message(text.into())
}

/// The `mode:` or `kind:` of a top-level block of a config file. Read as text:
/// the file is a template, not YAML.
fn block_value(config: &str, block: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in config.lines() {
        if !line.starts_with([' ', '#']) && !line.is_empty() {
            inside = line.trim_end() == format!("{block}:");
            continue;
        }
        if inside && let Some(value) = line.trim().strip_prefix(&format!("{key}:")) {
            let value = value.split(" #").next().unwrap_or("").trim();
            return Some(value.trim_matches(['"', '\'']).to_string());
        }
    }
    None
}

/// The `loco-rs` requirement and features `Cargo.toml` asks for.
fn loco_dependency(manifest: &toml::Table) -> Result<(String, Features)> {
    let table = |path: &[&str]| {
        path.iter()
            .try_fold(manifest, |table, key| table.get(*key)?.as_table())
    };
    let base = table(&["workspace", "dependencies"]).and_then(|t| t.get("loco-rs"));
    let own = table(&["dependencies"])
        .and_then(|t| t.get("loco-rs"))
        .ok_or_else(|| message("Cargo.toml has no `loco-rs` dependency: not a Loco app"))?;

    let mut version = None;
    let mut features = Features {
        default_features: true,
        names: Vec::new(),
    };
    for spec in base.into_iter().chain([own]) {
        match spec {
            toml::Value::String(v) => version = Some(format!(r#"version = "{v}""#)),
            toml::Value::Table(t) => {
                if let Some(path) = t.get("path").and_then(toml::Value::as_str) {
                    version = Some(format!(r#"version="*", path="{path}""#));
                } else if t.contains_key("version") {
                    version = Some(format!(r#"version = "{LOCO_VERSION}""#));
                }
                if t.get("default-features").and_then(toml::Value::as_bool) == Some(false) {
                    features.default_features = false;
                }
                let names = t.get("features").and_then(toml::Value::as_array);
                for name in names.into_iter().flatten().filter_map(toml::Value::as_str) {
                    features.add(name);
                }
            }
            _ => {}
        }
    }
    let version = version.unwrap_or_else(|| format!(r#"version = "{LOCO_VERSION}""#));
    Ok((version, features))
}

/// The `workers:` and `queue:` blocks of the app's config.
fn background(config: &str) -> Result<Option<Background>> {
    let Some(mode) = block_value(config, "workers", "mode") else {
        return Ok(None);
    };
    let queue = block_value(config, "queue", "kind");
    // The value may be a template that names the mode as its default.
    let named = ["BackgroundQueue", "BackgroundAsync", "ForegroundBlocking"]
        .into_iter()
        .find(|known| mode.contains(known));
    let mode = match (&queue, named) {
        (Some(_), _) => "BackgroundQueue",
        (None, Some(named)) => named,
        (None, None) => {
            return Err(message(format!(
                "config/development.yaml: cannot read `workers.mode: {mode}`"
            )))
        }
    };
    let queue_kind = match (mode, queue) {
        ("BackgroundQueue", Some(kind)) => ["Redis", "Postgres", "Sqlite"]
            .into_iter()
            .find(|known| kind.contains(known))
            .unwrap_or("Sqlite")
            .to_string(),
        ("BackgroundQueue", None) => "Sqlite".to_string(),
        _ => String::new(),
    };
    Ok(Some(Background {
        mode: mode.to_string(),
        queue_kind,
    }))
}

/// The settings that render the templates closest to the app at `root`.
///
/// # Errors
///
/// When `root` is not a Loco app.
pub fn detect(root: &Path) -> Result<Settings> {
    let manifest = fs::read_to_string(root.join("Cargo.toml"))
        .map_err(|_| message("no Cargo.toml here; run this from the app's root"))?;
    let manifest: toml::Table = manifest
        .parse()
        .map_err(|e| message(format!("Cargo.toml: {e}")))?;
    let name = manifest
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(toml::Value::as_str)
        .ok_or_else(|| message("Cargo.toml has no package name"))?;
    let (loco_version_text, features) = loco_dependency(&manifest)?;

    let has = |feature: &str| features.names.iter().any(|n| n == feature);
    let has_data = root.join("src/migrations").is_dir() || root.join("src/models").is_dir();
    let config = fs::read_to_string(root.join("config/development.yaml")).unwrap_or_default();
    // The URI the app connects to says which database; the features do when it
    // does not (an app with a SQLite queue enables both).
    let uri = block_value(&config, "database", "uri").unwrap_or_default();
    let db = if !has_data {
        None
    } else if uri.contains("postgres:") || uri.contains("postgresql:") {
        Some(Db::postgres())
    } else if uri.contains("sqlite:") {
        Some(Db::sqlite())
    } else if has("postgres") && !has("sqlite") && !features.default_features {
        Some(Db::postgres())
    } else {
        Some(Db::sqlite())
    };

    let background = background(&config)?;
    let asset = if crate::is_inertia(root) {
        Some(Asset { kind: "inertia" })
    } else if root.join("frontend").is_dir() {
        Some(Asset { kind: "client" })
    } else if root.join("src/initializers/view_engine.rs").is_file()
        || root.join("assets/static").is_dir()
    {
        // Not `assets/` alone: mail templates live there in every app.
        Some(Asset { kind: "server" })
    } else {
        None
    };

    Ok(Settings {
        package_name: name.to_string(),
        module_name: heck::ToSnakeCase::to_snake_case(name),
        // `generate authentication`, or the controller older apps started
        // with. Both need a database.
        auth: db.is_some()
            && (root.join("src/models/session.rs").is_file()
                || root.join("src/controllers/auth.rs").is_file()),
        mailer: root.join("src/mailers").is_dir(),
        db,
        background,
        asset,
        initializers: root
            .join("src/initializers/view_engine.rs")
            .is_file()
            .then_some(Initializers { view_engine: true }),
        features,
        loco_version_text,
        // What the app was made for, not the machine asking.
        os: if root.join("src/bin/tool.rs").is_file() {
            "windows"
        } else {
            "linux"
        },
        kamal: root.join("config/deploy.yml").is_file(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_blocks_of_a_templated_config() {
        let config = "server:\n  port: <%= x %>\nworkers:\n  # mode: no\n  mode: BackgroundQueue\nqueue:\n  kind: Redis\n";
        assert_eq!(
            block_value(config, "workers", "mode").as_deref(),
            Some("BackgroundQueue")
        );
        assert_eq!(
            block_value(config, "queue", "kind").as_deref(),
            Some("Redis")
        );
        assert_eq!(block_value(config, "server", "mode"), None);
    }

    #[test]
    fn reads_a_customised_workers_mode() {
        for config in [
            "workers:\n  mode: BackgroundQueue # prod-like\nqueue:\n  kind: \"Redis\"\n",
            "workers:\n  mode: <%= get_env(name=\"M\", default=\"BackgroundQueue\") %>\nqueue:\n  kind: Redis\n",
        ] {
            let found = background(config).unwrap().unwrap();
            assert_eq!(found.mode, "BackgroundQueue");
            assert_eq!(found.queue_kind, "Redis");
        }
        assert!(background("server:\n").unwrap().is_none());
        assert!(background("workers:\n  mode: whatever\n").is_err());
    }

    #[test]
    fn merges_the_workspace_dependency() {
        let manifest: toml::Table = r#"
            [workspace.dependencies]
            loco-rs = { version = "1.3", default-features = false }
            [dependencies]
            loco-rs = { workspace = true, features = ["postgres", "cli"] }
        "#
        .parse()
        .unwrap();
        let (version, features) = loco_dependency(&manifest).unwrap();
        assert_eq!(version, format!(r#"version = "{LOCO_VERSION}""#));
        assert!(!features.default_features);
        assert_eq!(features.names, ["postgres", "cli"]);
    }
}
