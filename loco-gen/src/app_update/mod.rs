//! `cargo loco app update`, Rails' `app:update`: the app's files against what
//! `loco new` of this version would write for the same choices.

pub mod diff;
pub mod fix;
mod profile;
pub mod template;

use std::{fs, path::Path, process::Command};

pub use profile::detect;

use crate::{Error, Result};

/// The paths the framework owns: compared unless every file is asked for. The
/// rest of a generated app is the app's own code, as in Rails.
const OWNED_DIRS: &[&str] = &[
    "config/", ".cargo/", ".github/", ".claude/", ".agents/", "src/bin/",
];
const OWNED_FILES: &[&str] = &[
    ".gitignore",
    ".rustfmt.toml",
    "rust-analyzer.toml",
    ".env.example",
    "AGENTS.md",
];

/// A template file as it would be written now, and what the app has.
#[derive(Debug, Clone)]
pub struct FileUpdate {
    /// Relative to the app's root, with `/` separators.
    pub path: String,
    /// `None` when the app has no such file.
    pub current: Option<Vec<u8>>,
    pub updated: Vec<u8>,
}

impl FileUpdate {
    #[must_use]
    pub fn identical(&self) -> bool {
        self.current.as_deref() == Some(self.updated.as_slice())
    }

    /// The unified diff, or a note for a file that is not text.
    #[must_use]
    pub fn diff(&self) -> String {
        let current = self.current.as_deref().unwrap_or_default();
        match (
            std::str::from_utf8(current),
            std::str::from_utf8(&self.updated),
        ) {
            (Ok(old), Ok(new)) => {
                let shown = diff::unified(old, new, &self.path);
                if shown.is_empty() && !self.identical() {
                    format!("{}: only the line endings differ\n", self.path)
                } else {
                    shown
                }
            }
            _ => format!("{}: binary files differ\n", self.path),
        }
    }

    /// The app's text with the differences in conflict markers; `None` for a
    /// file that is not text.
    #[must_use]
    pub fn merged(&self) -> Option<String> {
        let old = std::str::from_utf8(self.current.as_deref()?).ok()?;
        let new = std::str::from_utf8(&self.updated).ok()?;
        Some(like(old, &diff::conflict_markers(old, new)))
    }

    /// Writes the new content into the app.
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn write(&self, root: &Path) -> Result<()> {
        write(root, &self.path, &self.updated)
    }
}

/// `text` with the line endings of `like_this`.
fn like(like_this: &str, text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    if like_this.contains("\r\n") {
        text.replace('\n', "\r\n")
    } else {
        text
    }
}

/// An app that renamed its `workers` module gets the templates' files and code
/// under the new name.
fn follow_renames(rendered: template::Rendered, root: &Path, app: &str) -> template::Rendered {
    if !root.join("src/jobs").is_dir() || root.join("src/workers").exists() {
        return rendered;
    }
    rendered
        .into_iter()
        .map(|(path, content)| {
            let is_root = matches!(path.as_str(), "src/lib.rs" | "src/main.rs" | "tests/mod.rs");
            let content = match std::str::from_utf8(&content) {
                Ok(source) if path.ends_with(".rs") => {
                    fix::rename_workers(source, app, is_root).into_bytes()
                }
                _ => content,
            };
            let path = ["src", "tests"]
                .iter()
                .find_map(|base| {
                    path.strip_prefix(&format!("{base}/workers/"))
                        .map(|rest| format!("{base}/jobs/{rest}"))
                })
                .unwrap_or(path);
            (path, content)
        })
        .collect()
}

/// Writes `content` at `path` of the app, creating its directory.
///
/// # Errors
///
/// When the file cannot be written.
pub fn write(root: &Path, path: &str, content: &[u8]) -> Result<()> {
    let target = root.join(path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, content)?;
    Ok(())
}

fn owned(path: &str) -> bool {
    OWNED_FILES.contains(&path) || OWNED_DIRS.iter().any(|dir| path.starts_with(dir))
}

/// Renders `loco new` for `settings` into a temporary directory, under the
/// app's own module names.
fn render(settings: &template::Settings, root: &Path) -> Result<tree_fs::Tree> {
    let out = tree_fs::TreeBuilder::default()
        .drop(true)
        .create()
        .map_err(|e| Error::Message(format!("cannot create a temporary directory: {e}")))?;
    let rendered = follow_renames(template::render(settings)?, root, &settings.module_name);
    template::write_all(&rendered, &out.root)?;
    Ok(out)
}

/// The generated secrets differ on every render: a line that does is taken from
/// the app's line with the same key, so a secret is never offered for change.
fn keep_secrets(first: &str, second: &str, current: &str) -> String {
    let mut theirs = current.lines().filter(|l| key_of(l).is_some());
    let mut out = String::new();
    for (line, again) in first.lines().zip(second.lines()) {
        let kept = (line != again)
            .then(|| key_of(line))
            .flatten()
            .and_then(|key| theirs.find(|l| key_of(l) == Some(key)));
        out.push_str(kept.unwrap_or(line));
        out.push('\n');
    }
    if !first.ends_with('\n') {
        out.pop();
    }
    out
}

/// `    secret: x` is keyed by `    secret`.
fn key_of(line: &str) -> Option<&str> {
    line.split_once(": ").map(|(key, _)| key).filter(|key| {
        key.trim_start()
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_')
    })
}

/// `loco new` formats what it writes; do the same before comparing.
fn format_rust(root: &Path, rendered: &Path, path: &str) {
    if Path::new(path).extension().is_some_and(|e| e == "rs") {
        let mut command = Command::new("rustfmt");
        command.args(["--edition", "2021"]);
        let config = root.join(".rustfmt.toml");
        if config.is_file() {
            command.arg("--config-path").arg(config);
        }
        // Without rustfmt the file is compared as rendered.
        command.arg(rendered).output().ok();
    }
}

/// The template files for the app at `root`, each with what the app has; with
/// `all`, the app's own code too.
///
/// # Errors
///
/// When `root` is not a Loco app or the templates cannot be rendered.
pub fn plan(root: &Path, all: bool) -> Result<Vec<FileUpdate>> {
    let settings = detect(root)?;
    let paths: Vec<String> =
        follow_renames(template::render(&settings)?, root, &settings.module_name)
            .into_keys()
            .collect();
    let first = render(&settings, root)?;
    let second = render(&settings, root)?;
    let mut files = Vec::new();
    for path in paths {
        // The placeholder a fresh app has until its frontend is built.
        if path.starts_with("frontend/dist/") || !(all || owned(&path)) {
            continue;
        }
        let rendered = first.root.join(&path);
        format_rust(root, &rendered, &path);
        let mut updated = fs::read(&rendered)?;
        let current = fs::read(root.join(&path)).ok();
        if let Some(current) = &current {
            let other = second.root.join(&path);
            format_rust(root, &other, &path);
            let again = fs::read(&other)?;
            if again != updated
                && let (Ok(a), Ok(b), Ok(c)) = (
                    std::str::from_utf8(&updated),
                    std::str::from_utf8(&again),
                    std::str::from_utf8(current),
                )
            {
                updated = keep_secrets(a, b, c).into_bytes();
            }
            // A checkout with CRLF endings is not a change.
            if let (Ok(current), Ok(new)) =
                (std::str::from_utf8(current), std::str::from_utf8(&updated))
            {
                updated = like(current, new).into_bytes();
            }
        }
        files.push(FileUpdate {
            path,
            current,
            updated,
        });
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

    use loco_new::{
        generator::{executer::FileSystem, extract_default_template, Generator},
        settings,
        wizard::{AssetsOption, BackgroundOption, DBOption},
        OS,
    };

    use super::*;

    fn read(root: &Path, dir: PathBuf, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(root.join(&dir)).unwrap() {
            let entry = entry.unwrap();
            let path = dir.join(entry.file_name());
            if entry.path().is_dir() {
                read(root, path, out);
            } else {
                out.insert(
                    path.to_string_lossy().replace('\\', "/"),
                    fs::read(entry.path()).unwrap(),
                );
            }
        }
    }

    fn new_app(settings: settings::Settings) -> tree_fs::Tree {
        let source = extract_default_template().unwrap();
        let out = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        Generator::new(Arc::new(FileSystem::new(&source.root, &out.root)), settings)
            .run()
            .unwrap();
        fs::remove_dir_all(&source.root).ok();
        out
    }

    /// An app just made by `loco new` has nothing to update, whatever it was
    /// asked: the choices are read back from its files.
    #[test]
    fn a_new_app_is_up_to_date() {
        use loco_new::wizard::Selections;
        for (db, bg, asset) in [
            (
                DBOption::Sqlite,
                BackgroundOption::QueueSqlite,
                AssetsOption::Serverside,
            ),
            (
                DBOption::Postgres,
                BackgroundOption::QueuePostgres,
                AssetsOption::Clientside,
            ),
            (
                DBOption::Sqlite,
                BackgroundOption::Async,
                AssetsOption::None,
            ),
            (
                DBOption::None,
                BackgroundOption::Blocking,
                AssetsOption::None,
            ),
        ] {
            let asked = format!("{db} {bg} {asset}");
            let selections = Selections {
                db,
                background: bg,
                asset,
            };
            let app = new_app(settings::Settings::from_wizard(
                "demo",
                &selections,
                OS::Linux,
            ));
            let files = list_rust(&app.root, PathBuf::new());
            for file in files {
                format_rust(&app.root, &app.root.join(&file), &file);
            }
            // As Git for Windows checks a file out.
            let ignore = app.root.join(".gitignore");
            let crlf = fs::read_to_string(&ignore).unwrap().replace('\n', "\r\n");
            fs::write(&ignore, crlf).unwrap();
            let plan = plan(&app.root, true).unwrap();
            assert!(plan.len() > 10);
            let stale: Vec<String> = plan
                .iter()
                .filter(|f| !f.identical())
                .map(FileUpdate::diff)
                .collect();
            assert!(stale.is_empty(), "{asked}\n{}", stale.join("\n"));
        }
    }

    fn list_rust(root: &Path, dir: PathBuf) -> Vec<String> {
        let mut out = BTreeMap::new();
        read(root, dir, &mut out);
        out.into_keys().filter(|p| p.ends_with(".rs")).collect()
    }

    /// The replay writes the files `loco new` writes, with the same content
    /// apart from the generated secrets.
    #[test]
    fn a_replay_is_what_loco_new_writes() {
        for (db, background, asset, auth) in [
            (
                DBOption::Sqlite,
                Some(BackgroundOption::Async),
                AssetsOption::Serverside,
                true,
            ),
            (
                DBOption::Postgres,
                Some(BackgroundOption::QueueRedis),
                AssetsOption::Clientside,
                true,
            ),
            (DBOption::None, None, AssetsOption::None, false),
        ] {
            let theirs = settings::Settings {
                package_name: "demo".to_string(),
                module_name: "demo".to_string(),
                db: db.clone().into(),
                background: background.clone().and_then(Into::into),
                asset: asset.clone().into(),
                auth,
                mailer: auth,
                initializers: (asset == AssetsOption::Serverside)
                    .then_some(settings::Initializers { view_engine: true }),
                features: settings::Features::default(),
                loco_version_text: r#"version = "1.0""#.to_string(),
                os: OS::Linux,
            };
            let ours = template::Settings {
                package_name: "demo".to_string(),
                module_name: "demo".to_string(),
                db: theirs.db.as_ref().map(|d| match d.kind {
                    DBOption::Postgres => template::Db::postgres(),
                    _ => template::Db::sqlite(),
                }),
                background: theirs.background.as_ref().map(|b| template::Background {
                    mode: b.mode.clone(),
                    queue_kind: b.queue_kind.clone(),
                }),
                asset: theirs.asset.as_ref().map(|a| template::Asset {
                    kind: if a.kind == AssetsOption::Clientside {
                        "client"
                    } else {
                        "server"
                    },
                }),
                auth,
                mailer: auth,
                initializers: theirs
                    .initializers
                    .as_ref()
                    .map(|_| template::Initializers { view_engine: true }),
                features: template::Features {
                    default_features: true,
                    names: Vec::new(),
                },
                loco_version_text: r#"version = "1.0""#.to_string(),
                os: "linux",
            };

            let source = extract_default_template().unwrap();
            let out = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
            Generator::new(Arc::new(FileSystem::new(&source.root, &out.root)), theirs)
                .run()
                .unwrap();
            fs::remove_dir_all(&source.root).ok();
            let mut expected = BTreeMap::new();
            read(&out.root, PathBuf::new(), &mut expected);

            let actual = template::render(&ours).unwrap();
            assert_eq!(
                actual.keys().collect::<Vec<_>>(),
                expected.keys().collect::<Vec<_>>()
            );
            for (path, content) in actual {
                let theirs = &expected[&path];
                if content != *theirs {
                    // Only a secret may differ.
                    let (a, b) = (
                        String::from_utf8_lossy(&content),
                        String::from_utf8_lossy(theirs),
                    );
                    for (a, b) in a.lines().zip(b.lines()) {
                        assert!(
                            a == b || a.trim_start().starts_with("secret: "),
                            "{path}: {a} != {b}"
                        );
                    }
                    assert_eq!(a.lines().count(), b.lines().count(), "{path}");
                }
            }
        }
    }

    #[test]
    fn a_secret_stays_the_apps_own() {
        let first = "auth:\n  secret: AAAA\n  expiration: 1\n";
        let second = "auth:\n  secret: BBBB\n  expiration: 1\n";
        let current = "auth:\n  secret: mine\n  expiration: 2\n";
        assert_eq!(
            keep_secrets(first, second, current),
            "auth:\n  secret: mine\n  expiration: 1\n"
        );
    }
}
