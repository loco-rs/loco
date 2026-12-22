//! `cargo loco app update`, Rails' `app:update`: the app's files against what
//! `loco new` of this version would write for the same choices.

pub mod diff;
pub mod fix;
mod profile;
pub mod template;

use std::{collections::BTreeMap, fs, path::Path, process::Command};

pub use profile::detect;

use crate::{Error, Result};

/// The paths the framework owns: compared unless every file is asked for. The
/// rest of a generated app is the app's own code, as in Rails.
const OWNED_DIRS: &[&str] = &[
    "bin/", ".kamal/", "config/", ".cargo/", ".github/", ".claude/", ".agents/", "src/bin/",
];
const OWNED_FILES: &[&str] = &[
    "Dockerfile",
    ".dockerignore",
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
    fs::write(&target, content)?;
    // As `loco new` leaves the scripts it writes.
    #[cfg(unix)]
    if path.starts_with("bin/") {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn owned(path: &str) -> bool {
    OWNED_FILES.contains(&path) || OWNED_DIRS.iter().any(|dir| path.starts_with(dir))
}

/// The version and name of a migration file: `m20250101_120000`, `create_users`.
fn migration(path: &str) -> Option<(&str, &str)> {
    let module = path.strip_prefix("src/migrations/")?.strip_suffix(".rs")?;
    let (version, name) = (module.get(..16)?, module.get(16..)?);
    let digits = version.bytes().enumerate().all(|(i, b)| match i {
        0 => b == b'm',
        9 => b == b'_',
        _ => b.is_ascii_digit(),
    });
    (digits && name.starts_with('_')).then_some((version, &name[1..]))
}

/// A generated migration is stamped with the time it was rendered. Give it the
/// name the app's own has, so the two are compared; `known` keeps one name per
/// migration across renderings.
fn settle_migrations(
    rendered: template::Rendered,
    root: &Path,
    known: &mut BTreeMap<String, String>,
) -> template::Rendered {
    let apps: Vec<String> = fs::read_dir(root.join("src/migrations"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| format!("src/migrations/{}", e.file_name().to_string_lossy()))
        .collect();
    let mut renames = Vec::new();
    for path in rendered.keys() {
        let Some((version, name)) = migration(path) else {
            continue;
        };
        let made = format!("{version}_{name}");
        let module = known.entry(name.to_string()).or_insert_with(|| {
            apps.iter()
                .filter_map(|p| migration(p))
                .find(|(_, other)| *other == name)
                .map_or_else(|| made.clone(), |(v, n)| format!("{v}_{n}"))
        });
        renames.push((made, module.clone()));
    }
    rendered
        .into_iter()
        .map(|(mut path, mut content)| {
            for (from, to) in &renames {
                path = path.replace(from, to);
                if let Ok(text) = std::str::from_utf8(&content)
                    && text.contains(from)
                {
                    content = text.replace(from, to).into_bytes();
                }
            }
            (path, content)
        })
        .collect()
}

/// Writes a rendering into a temporary directory.
fn lay_out(rendered: &template::Rendered) -> Result<tree_fs::Tree> {
    let out = tree_fs::TreeBuilder::default()
        .drop(true)
        .create()
        .map_err(|e| Error::Message(format!("cannot create a temporary directory: {e}")))?;
    template::write_all(rendered, &out.root)?;
    Ok(out)
}

/// The generated secrets differ on every render: a line that does is taken from
/// the app's line with the same key, so a secret is never offered for change.
fn keep_secrets(first: &str, second: &str, current: &str) -> String {
    // The n-th `secret` of the template is the app's n-th.
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut out = String::new();
    for (line, again) in first.lines().zip(second.lines()) {
        let mut kept = None;
        if let Some(key) = key_of(line) {
            let nth = seen.entry(key).or_insert(0);
            if line != again {
                kept = current.lines().filter(|l| key_of(l) == Some(key)).nth(*nth);
            }
            *nth += 1;
        }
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
pub fn plan(root: &Path, all: bool, templates: &template::Templates) -> Result<Vec<FileUpdate>> {
    let settings = detect(root)?;
    let mut known = BTreeMap::new();
    let first = settle_migrations(template::render(templates, &settings)?, root, &mut known);
    let second = settle_migrations(template::render(templates, &settings)?, root, &mut known);
    let paths: Vec<String> = first.keys().cloned().collect();
    let (first, second) = (lay_out(&first)?, lay_out(&second)?);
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
    use std::{borrow::Cow, path::PathBuf, sync::Arc};

    use loco_new::{
        generator::{executer::FileSystem, extract_default_template, operations, Generator},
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

    /// The templates as `loco-rs` embeds them.
    fn templates() -> template::Templates {
        let source = extract_default_template().unwrap();
        let files = template::read_all(&source.root)
            .unwrap()
            .into_iter()
            .map(|(path, content)| (path, Cow::Owned(content)))
            .collect();
        fs::remove_dir_all(&source.root).ok();
        let operations = operations::record().unwrap();
        template::Templates {
            lists: operations.lists,
            keys: operations.keys,
            files,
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
        let templates = templates();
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
                AssetsOption::Inertia,
            ),
            (
                DBOption::None,
                BackgroundOption::Async,
                AssetsOption::Inertia,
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
            let plan = plan(&app.root, true, &templates).unwrap();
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
        let templates = templates();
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
            (
                DBOption::Sqlite,
                Some(BackgroundOption::Async),
                AssetsOption::Inertia,
                true,
            ),
            (DBOption::None, None, AssetsOption::Inertia, false),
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
                kamal: auth,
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
                    kind: match a.kind {
                        AssetsOption::Clientside => "client",
                        AssetsOption::Inertia => "inertia",
                        _ => "server",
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
                kamal: auth,
            };

            let source = extract_default_template().unwrap();
            let out = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
            Generator::new(Arc::new(FileSystem::new(&source.root, &out.root)), theirs)
                .run()
                .unwrap();
            fs::remove_dir_all(&source.root).ok();
            let mut expected = BTreeMap::new();
            read(&out.root, PathBuf::new(), &mut expected);

            // Migrations are named after the second they were made in.
            let expected = settle_migrations(expected, &out.root, &mut BTreeMap::new());
            let actual = settle_migrations(
                template::render(&templates, &ours).unwrap(),
                &out.root,
                &mut BTreeMap::new(),
            );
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
        // The first `secret` is fixed, the second generated.
        let first = "auth:\n  secret: dev\n  secret: AAAA\n  expiration: 1\n";
        let second = "auth:\n  secret: dev\n  secret: BBBB\n  expiration: 1\n";
        let current = "auth:\n  secret: dev\n  secret: mine\n  expiration: 2\n";
        assert_eq!(
            keep_secrets(first, second, current),
            "auth:\n  secret: dev\n  secret: mine\n  expiration: 1\n"
        );
    }
}
