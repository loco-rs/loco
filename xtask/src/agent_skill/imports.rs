//! Compiles an import of everything the indexes list.
//!
//! The indexes promise that a path in them can be written in an app. So this
//! reads the finished files back, as a reader would, and has the compiler
//! resolve every type, trait, function, constant, macro and variant in them,
//! from a crate that depends on `loco-rs` the way an app does:
//!
//! - with every feature on, all of it must resolve;
//! - with few features on, everything not marked as needing one of the others
//!   must still resolve, which is what makes the marks true.

use std::{
    collections::BTreeSet,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;

use super::names::Needs;

/// One importable path from an index, with what it needs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    pub path: String,
    pub needs: Needs,
}

/// Every path `index` (an `api-index.md` or `orm-index.md` text) tells its
/// reader they can import. `root` is the path the crate is named by.
#[must_use]
pub fn entries(index: &str, root: &str) -> Vec<Entry> {
    let mut found = BTreeSet::new();
    let mut module: Option<(String, Needs)> = None;
    let mut owner: Option<(String, Needs)> = None;
    for line in index.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            owner = None;
            module = heading.strip_prefix('`').and_then(|h| {
                let (name, rest) = h.split_once('`')?;
                let path = if name == root {
                    root.to_string()
                } else if name.starts_with(&format!("{root}::")) {
                    // A prelude: its members are listed as one paragraph.
                    return None;
                } else {
                    format!("{root}::{name}")
                };
                Some((path, mark(rest)))
            });
        } else if let Some(heading) = line.strip_prefix("### `") {
            let Some((module, module_needs)) = &module else {
                continue;
            };
            let (name, rest) = heading.split_once('`').unwrap_or((heading, ""));
            let name = name.split('<').next().unwrap_or(name);
            let needs = module_needs.and(&mark(rest));
            let path = format!("{module}::{name}");
            found.insert(Entry {
                path: path.clone(),
                needs: needs.clone(),
            });
            owner = Some((path, needs));
        } else if let Some(bullet) = line.strip_prefix("- `") {
            let Some((kind, rest)) = bullet.split_once("` **") else {
                continue;
            };
            let Some((name, rest)) = rest.split_once("**") else {
                continue;
            };
            let (parent, needs) = match (&owner, &module) {
                // Methods and fields belong to the type, which is imported.
                (Some(_), _) if kind != "variant" => continue,
                (Some(parent), _) | (None, Some(parent)) => parent,
                (None, None) => continue,
            };
            found.insert(Entry {
                path: format!("{parent}::{name}"),
                needs: needs.and(&mark(rest)),
            });
        }
    }
    found.into_iter().collect()
}

/// The feature mark after a name: ` (needs feature ..)`.
fn mark(rest: &str) -> Needs {
    rest.strip_prefix(" (needs feature ")
        .and_then(|r| r.split_once(')'))
        .map(|(text, _)| Needs::parse(text))
        .unwrap_or_default()
}

/// A build of the app the imports are compiled in.
struct Build {
    name: &'static str,
    /// The features `loco-rs` is built with, or `None` for all of them.
    features: Option<&'static [&'static str]>,
}

const BUILDS: &[Build] = &[
    Build {
        name: "all features",
        features: None,
    },
    Build {
        name: "no features",
        features: Some(&[]),
    },
    Build {
        name: "sqlite",
        features: Some(&["sqlite"]),
    },
    Build {
        name: "postgres",
        features: Some(&["postgres"]),
    },
];

/// Compile an import of every entry in the indexes under `project_dir`.
///
/// # Errors
///
/// Returns every path that does not resolve, with the compiler's reason.
pub fn check(project_dir: &Path) -> eyre::Result<()> {
    let mut all = Vec::new();
    for index in super::CRATES {
        let text = fs::read_to_string(project_dir.join(index.out))?;
        let mut found = entries(&text, index.root);
        // The whole ORM comes with a database driver.
        if index.root != "loco_rs" {
            let db = Needs::parse("`postgres` or `sqlite`");
            for entry in &mut found {
                entry.needs = entry.needs.and(&db);
            }
        }
        println!("import check: {} entries in {}", found.len(), index.out);
        all.extend(found);
    }

    let dir = project_dir.join("target/agent-skill/import-check");
    fs::create_dir_all(dir.join("src"))?;
    fs::copy(project_dir.join("Cargo.lock"), dir.join("Cargo.lock"))?;
    let mut failures = Vec::new();
    for build in BUILDS {
        let chosen: Vec<&Entry> = all
            .iter()
            .filter(|e| build.features.is_none_or(|on| e.needs.met_by(on)))
            .collect();
        let failed = compile(project_dir, &dir, build, &chosen)?;
        println!(
            "import check: {}: {} of {} entries failed",
            build.name,
            failed.len(),
            chosen.len()
        );
        failures.extend(
            failed
                .into_iter()
                .map(|f| format!("{f} (with {})", build.name)),
        );
    }
    if !failures.is_empty() {
        eyre::bail!(
            "{} indexed paths cannot be imported:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
    Ok(())
}

/// `cargo check` a crate that imports `entries`, one per line, and return the
/// entries whose line the compiler rejects.
fn compile(
    project_dir: &Path,
    dir: &PathBuf,
    build: &Build,
    entries: &[&Entry],
) -> eyre::Result<Vec<String>> {
    let features = match build.features {
        None => all_features(project_dir)?,
        Some(on) => on.iter().map(ToString::to_string).collect(),
    };
    fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"agent-skill-import-check\"\nversion = \"0.0.0\"\n\
             edition = \"2024\"\npublish = false\n\n[workspace]\n\n[dependencies]\n\
             loco-rs = {{ path = \"{}\", default-features = false, features = {features:?} }}\n",
            project_dir.canonicalize()?.display()
        ),
    )?;
    let mut source = String::new();
    for entry in entries {
        // `as _` where the name would clash is allowed for traits only, so
        // every import gets a scope of its own instead.
        let _ = writeln!(source, "const _: () = {{ use {}; }};", entry.path);
    }
    fs::write(
        dir.join("src/lib.rs"),
        format!("#![allow(unused_imports, deprecated)] {source}"),
    )?;

    let output = duct::cmd!("cargo", "check", "--message-format=json")
        .dir(dir)
        .env("CARGO_TARGET_DIR", project_dir.join("target/agent-skill"))
        .stdout_capture()
        .unchecked()
        .run()?;
    let mut failed = Vec::new();
    let mut elsewhere = Vec::new();
    for message in String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        let error = message.pointer("/message/level").and_then(Value::as_str) == Some("error");
        let text = message
            .pointer("/message/message")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !error || text.starts_with("aborting") {
            continue;
        }
        let ours = message
            .pointer("/target/name")
            .and_then(Value::as_str)
            .is_some_and(|n| n.starts_with("agent"));
        let line = message
            .pointer("/message/spans")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|s| s.get("is_primary").and_then(Value::as_bool) == Some(true))
            .and_then(|s| s.get("line_start")?.as_u64())
            .and_then(|l| usize::try_from(l).ok());
        match line.and_then(|l| entries.get(l - 1)).filter(|_| ours) {
            Some(entry) => failed.push(format!("{}: {text}", entry.path)),
            None => elsewhere.push(text.to_string()),
        }
    }
    if failed.is_empty() && !output.status.success() {
        eyre::bail!(
            "the import check did not build with {}: {}",
            build.name,
            elsewhere.join("; ")
        );
    }
    failed.sort();
    failed.dedup();
    Ok(failed)
}

/// Every feature `loco-rs` has.
fn all_features(project_dir: &Path) -> eyre::Result<Vec<String>> {
    let metadata = cargo_metadata::MetadataCommand::new()
        .current_dir(project_dir)
        .no_deps()
        .exec()?;
    metadata
        .packages
        .iter()
        .find(|p| p.name.as_str() == "loco-rs")
        .map(|p| p.features.keys().cloned().collect())
        .ok_or_else(|| eyre::eyre!("no `loco-rs` package in the workspace"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_index_reads_back_as_the_paths_it_promises() {
        let index = "# title\n\n## `loco_rs::prelude`\n\n`Error`\n\n## `loco_rs`\n\n\
             - `fn` **spawn**`(f: F)`\n\n## `cache` (needs feature `redis`)\n\n\
             - `struct` **Cache** — a cache\n\n### `Driver<T>`\n\n- `variant` **Null**\n\
             - `fn` **get**`(&self)`\n\n## Types\n\n### `Pending`\n\n- `fn` **on**`(self)`\n";
        let found = entries(index, "loco_rs");
        let paths: Vec<_> = found.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "loco_rs::cache::Cache",
                "loco_rs::cache::Driver",
                "loco_rs::cache::Driver::Null",
                "loco_rs::spawn",
            ]
        );
        assert!(found[0].needs.met_by(&["redis"]) && !found[0].needs.met_by(&[]));
        assert!(found[3].needs.is_empty());
    }
}
