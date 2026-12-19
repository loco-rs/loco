//! Migration files on disk (SPEC §10.1, D250): `Migrations::from_dir` lists a directory of
//! version-first files the way Rails' `MigrationContext` does, and `copy_migrations` copies a
//! source directory's migrations into another (`ActiveRecord::Migration.copy`).
//!
//! A migration is a Rust type (§10.1), so a file read from disk is known by its version, name
//! and scope only; running it does nothing. What this is for is the bookkeeping around the files:
//! status, pending checks, versions and moving them between apps.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};

use super::{Change, Entry, Migrations, Schema};
use crate::error::{Error, Result};

/// One migration file: `<version>_<name>[.<scope>].<ext>`, e.g. `20100726101010_people_have_hobbies.bukkits.rb`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationFile {
    /// The leading digits of the file name.
    pub version: i64,
    /// The snake-case name (`people_have_hobbies`).
    pub name: String,
    /// What follows the name (`bukkits`), if anything.
    pub scope: Option<String>,
    /// Where the file is.
    pub path: PathBuf,
}

impl MigrationFile {
    /// The name as a type name (`PeopleHaveHobbies`), what Rails calls `migration.name`.
    #[must_use]
    pub fn class_name(&self) -> String {
        class_name(&self.name)
    }

    /// Parse `<digits>_<name>[.<scope>].rb|rs`; `None` for any other file name.
    fn parse(path: &Path) -> Option<Self> {
        let file = path.file_name()?.to_str()?;
        let stem = file
            .strip_suffix(".rb")
            .or_else(|| file.strip_suffix(".rs"))?;
        let (version, rest) = stem.split_once('_')?;
        if version.is_empty() || !version.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let (name, scope) = match rest.split_once('.') {
            Some((n, s)) => (n, Some(s)),
            None => (rest, None),
        };
        let word = |s: &str| {
            s.bytes()
                .all(|b| b == b'_' || b.is_ascii_lowercase() || b.is_ascii_digit())
        };
        if !word(name) || scope.is_some_and(|s| !word(s)) {
            return None;
        }
        Some(Self {
            version: version.parse().ok()?,
            name: name.to_owned(),
            scope: scope.filter(|s| !s.is_empty()).map(str::to_owned),
            path: path.to_owned(),
        })
    }
}

/// `people_have_hobbies` as `PeopleHaveHobbies`.
#[must_use]
pub fn class_name(name: &str) -> String {
    name.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect()
}

/// A migration read from a file: it does nothing when it runs.
struct FromFile;

impl Change for FromFile {
    fn up(&self, _: &mut Schema) {}
    fn down(&self, _: &mut Schema) {}
}

pub(super) fn io(path: &Path, e: &std::io::Error) -> Error {
    Error::Io {
        path: path.display().to_string(),
        kind: e.kind(),
        message: e.to_string(),
    }
}

/// Every migration file under `dir`, in subdirectories too, ordered by version. Two files with
/// one version or one name are `Error::Configuration` (Rails `DuplicateMigrationVersionError` /
/// `DuplicateMigrationNameError`).
pub fn scan(dirs: &[&Path]) -> Result<Vec<MigrationFile>> {
    fn walk(dir: &Path, out: &mut Vec<MigrationFile>) -> Result<()> {
        let mut entries = std::fs::read_dir(dir)
            .map_err(|e| io(dir, &e))?
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|e| io(dir, &e))?;
        entries.sort_by_key(std::fs::DirEntry::path);
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out)?;
            } else if let Some(file) = MigrationFile::parse(&path) {
                out.push(file);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    for dir in dirs {
        if dir.exists() {
            walk(dir, &mut files)?;
        }
    }
    files.sort_by_key(|f| f.version);
    for pair in files.windows(2) {
        if pair[0].version == pair[1].version {
            return Err(Error::Configuration(format!(
                "two migrations have version {}",
                pair[0].version
            )));
        }
    }
    let mut names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    names.sort_unstable();
    if let Some(pair) = names.windows(2).find(|w| w[0] == w[1]) {
        return Err(Error::Configuration(format!(
            "two migrations are named {}",
            class_name(pair[0])
        )));
    }
    Ok(files)
}

impl Migrations {
    /// The migrations of a directory of files (`MigrationContext.new(path).migrations`).
    pub fn from_dir(dir: impl AsRef<Path>) -> Result<Self> {
        Self::from_dirs(&[dir.as_ref()])
    }

    /// [`from_dir`](Self::from_dir) for `dir` read relative to `base` (an absolute `dir` is used
    /// as it is): no test or tool needs to change the process's working directory.
    pub fn from_dir_in(base: impl AsRef<Path>, dir: impl AsRef<Path>) -> Result<Self> {
        Self::from_dir(base.as_ref().join(dir))
    }

    /// The migrations of several directories, merged in version order. A file with a scope
    /// (`..._name.bukkits.rb`) is a scoped migration (`add_scoped`).
    pub fn from_dirs(dirs: &[&Path]) -> Result<Self> {
        let mut migrations = Self::new();
        for file in scan(dirs)? {
            migrations.entries.push(Entry {
                version: file.version,
                name: file.name,
                scope: file.scope,
                migration: std::sync::Arc::new(FromFile),
                names: migrations.names.clone(),
            });
        }
        Ok(migrations)
    }
}

/// Called for each skipped migration.
type OnSkip<'a> = Box<dyn FnMut(&str, &MigrationFile) + 'a>;
/// Called for each copied migration.
type OnCopy<'a> = Box<dyn FnMut(&str, &MigrationFile, &Path) + 'a>;

/// What `copy_migrations` does besides copying.
pub struct CopyOptions<'a> {
    now: DateTime<Utc>,
    timestamped: bool,
    on_skip: Option<OnSkip<'a>>,
    on_copy: Option<OnCopy<'a>>,
}

impl Default for CopyOptions<'_> {
    fn default() -> Self {
        Self {
            now: Utc::now(),
            timestamped: true,
            on_skip: None,
            on_copy: None,
        }
    }
}

impl<'a> CopyOptions<'a> {
    /// The instant new timestamps start from (Rails `travel_to`). `CopyOptions::default()` reads
    /// the system clock unless this or [`on`](Self::on) is called.
    #[must_use]
    pub const fn at(mut self, now: DateTime<Utc>) -> Self {
        self.now = now;
        self
    }

    /// "Now" is `db`'s clock (so a travelled clock numbers the copies).
    #[must_use]
    pub fn on(mut self, db: &impl crate::exec::Executor) -> Self {
        self.now = db.now();
        self
    }

    /// Number copies `last + 1` instead of by timestamp (Rails `timestamped_migrations = false`).
    #[must_use]
    pub const fn sequential(mut self) -> Self {
        self.timestamped = false;
        self
    }

    /// Called with `(scope, migration)` for a migration left out because the destination has a
    /// migration of that name from another scope.
    #[must_use]
    pub fn on_skip(mut self, f: impl FnMut(&str, &MigrationFile) + 'a) -> Self {
        self.on_skip = Some(Box::new(f));
        self
    }

    /// Called with `(scope, copy, original path)` after each copy.
    #[must_use]
    pub fn on_copy(mut self, f: impl FnMut(&str, &MigrationFile, &Path) + 'a) -> Self {
        self.on_copy = Some(Box::new(f));
        self
    }
}

/// `ActiveRecord::Migration.copy(destination, sources)`: copy every migration of each source
/// `(scope, dir)` into `destination` (made if missing) as `<version>_<name>.<scope>.<ext>`,
/// numbered after the last migration there, with a `This migration comes from <scope>
/// (originally <version>)` comment. A name the destination already has is left out. Returns the
/// copies in order.
pub fn copy_migrations(
    destination: &Path,
    sources: &[(&str, &Path)],
    mut options: CopyOptions<'_>,
) -> Result<Vec<MigrationFile>> {
    std::fs::create_dir_all(destination).map_err(|e| io(destination, &e))?;
    let mut present = scan(&[destination])?;
    let mut last = present.last().map(|f| f.version);
    let mut copied = Vec::new();
    for (scope, dir) in sources {
        for migration in scan(&[dir])? {
            if let Some(dup) = present.iter().find(|m| m.name == migration.name) {
                if dup.scope.as_deref() != Some(*scope)
                    && let Some(f) = options.on_skip.as_mut()
                {
                    f(scope, &migration);
                }
                continue;
            }
            let next = last.map_or(0, |v| v + 1);
            let version = if options.timestamped {
                options
                    .now
                    .format("%Y%m%d%H%M%S")
                    .to_string()
                    .parse::<i64>()
                    .map_or(next, |t| t.max(next))
            } else {
                next
            };
            let source = std::fs::read(&migration.path).map_err(|e| io(&migration.path, &e))?;
            let ext = migration
                .path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("rs");
            let path = destination.join(format!("{version}_{}.{scope}.{ext}", migration.name));
            let marker = if ext == "rb" { "#" } else { "//" };
            let body = with_comment(
                &source,
                &format!(
                    "{marker} This migration comes from {scope} (originally {})\n",
                    migration.version
                ),
                ext == "rb",
            );
            std::fs::write(&path, body).map_err(|e| io(&path, &e))?;
            let file = MigrationFile {
                version,
                name: migration.name.clone(),
                scope: Some((*scope).to_owned()),
                path,
            };
            if let Some(f) = options.on_copy.as_mut() {
                f(scope, &file, &migration.path);
            }
            last = Some(version);
            present.push(file.clone());
            copied.push(file);
        }
    }
    Ok(copied)
}

/// Put `comment` first, after any magic comments (`# frozen_string_literal: true`,
/// `# coding: ..`) so they keep working. Works on bytes: a source in another encoding
/// (`# coding: ISO-8859-15`) is copied as it is.
fn with_comment(source: &[u8], comment: &str, ruby: bool) -> Vec<u8> {
    let mut magic: Vec<u8> = Vec::new();
    let mut rest = source;
    loop {
        if !ruby {
            break;
        }
        let Some(end) = rest.iter().position(|b| *b == b'\n') else {
            break;
        };
        let line = &rest[..end];
        let text = String::from_utf8_lossy(line);
        let l = text.trim_start_matches('#').trim_start();
        if text.starts_with('#')
            && (l.starts_with("frozen_string_literal:") || l.contains("coding:"))
        {
            magic.extend_from_slice(&rest[..=end]);
            rest = &rest[end + 1..];
        } else {
            break;
        }
    }
    if !magic.is_empty() && rest.first() == Some(&b'\n') {
        magic.push(b'\n');
        rest = &rest[1..];
    }
    let mut out = magic;
    out.extend_from_slice(comment.as_bytes());
    out.extend_from_slice(rest);
    out
}
