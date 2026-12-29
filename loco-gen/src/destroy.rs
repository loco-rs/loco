//! `cargo loco destroy <generator> <name>`: undo what `generate` wrote.
//!
//! Rails replays a generator backwards. Here a generator also wires what it
//! writes into files the app owns, and the app edits those, so every run is
//! recorded instead: [`Snapshot::take`] before it, [`Snapshot::record`] after
//! it, and [`destroy`] reads the record back. Records live in
//! `.loco/generated/`, one small JSON file per run, and belong in git, so a
//! colleague can undo a generation too.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use heck::{ToSnakeCase, ToUpperCamelCase};
use serde::{Deserialize, Serialize};

use super::{inflect::Inflect, Error, Result};

/// Where the records are, below the app's root.
pub const RECORDS: &str = ".loco/generated";

/// Folders no generator writes to.
const SKIPPED: [&str; 6] = [".git", ".loco", "target", "node_modules", "dist", "log"];

/// Files larger than this are data, not source.
const MAX_SIZE: u64 = 1024 * 1024;

/// The app's text files at one moment.
pub struct Snapshot {
    root: PathBuf,
    files: BTreeMap<String, String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    /// Files the run created, with a digest of what it wrote.
    #[serde(default)]
    created: BTreeMap<String, String>,
    /// Files the run created that later runs add to or use, such as
    /// `src/jobs/mod.rs` and the layouts of the mails, with a digest of what is
    /// in them for no run in particular.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    shared: BTreeMap<String, String>,
    /// What it changed in files that were there.
    #[serde(default)]
    changed: BTreeMap<String, Vec<Hunk>>,
}

/// Lines a run added in one place, and those they replaced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Hunk {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    removed: Vec<String>,
    added: Vec<String>,
}

impl Record {
    fn is_empty(&self) -> bool {
        self.created.is_empty() && self.shared.is_empty() && self.changed.is_empty()
    }

    fn write(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_string_pretty(self).map_err(Error::msg)?;
        fs::write(path, json + "\n")?;
        Ok(())
    }
}

impl Hunk {
    /// Itself, or one hunk for every module when it only declares modules. The attributes above a
    /// module stay with it, as they do when rustfmt sorts the list.
    fn declarations(&self) -> Vec<Self> {
        let is_attribute = |line: &str| {
            let line = line.trim();
            line.starts_with("#[") && line.ends_with(']')
        };
        let mut modules: Vec<Self> = Vec::new();
        let mut attributes: Vec<String> = Vec::new();
        for line in &self.added {
            if declared(line).is_some() {
                let mut added = std::mem::take(&mut attributes);
                added.push(line.clone());
                modules.push(Self {
                    removed: Vec::new(),
                    added,
                });
            } else if is_attribute(line) {
                attributes.push(line.clone());
            } else {
                return vec![self.clone()];
            }
        }
        if self.removed.is_empty() && attributes.is_empty() {
            modules
        } else {
            vec![self.clone()]
        }
    }

    fn line(line: &str) -> Self {
        Self {
            removed: Vec::new(),
            added: vec![line.to_string()],
        }
    }
}

/// What [`destroy`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Destroyed {
    /// Files it deleted.
    pub deleted: Vec<String>,
    /// Files it took the generated lines out of.
    pub restored: Vec<String>,
    /// Files with generated lines it could not find again; only when forced.
    pub left: Vec<String>,
}

/// Why nothing was destroyed.
#[derive(thiserror::Error, Debug)]
pub enum DestroyError {
    /// There is no record of such a run.
    #[error(
        "there is no record of `generate {generator}{}`, so there is nothing to undo",
        name.as_ref().map(|name| format!(" {name}")).unwrap_or_default()
    )]
    NotGenerated {
        generator: String,
        name: Option<String>,
    },
    /// These files are not as `generate` left them.
    #[error("edited since they were generated: {}", .0.join(", "))]
    Edited(Vec<String>),
    /// A later run uses what this one made.
    #[error("`{file}` is also what `generate {later}` works with, so that goes first")]
    Needed { file: String, later: String },
    #[error(transparent)]
    Other(#[from] Error),
}

impl From<std::io::Error> for DestroyError {
    fn from(err: std::io::Error) -> Self {
        Self::Other(err.into())
    }
}

impl Snapshot {
    /// Reads the app's files.
    ///
    /// # Errors
    ///
    /// When a folder cannot be read.
    pub fn take(root: &Path) -> Result<Self> {
        let mut files = BTreeMap::new();
        read_tree(root, root, &mut files)?;
        Ok(Self {
            root: root.to_path_buf(),
            files,
        })
    }

    /// Checks that the run can be recorded, before it writes anything.
    ///
    /// # Errors
    ///
    /// When the folder of the records cannot be written to, or the record of an earlier run cannot
    /// be read.
    pub fn can_record(&self, generator: &str, name: Option<&str>) -> Result<()> {
        let probe = format!("{RECORDS}/.probe");
        let written = fs::create_dir_all(self.root.join(RECORDS))
            .and_then(|()| fs::write(self.root.join(&probe), ""))
            .and_then(|()| fs::remove_file(self.root.join(&probe)));
        remove_empty_dirs(&self.root, &probe);
        written.map_err(|err| {
            Error::Message(format!(
                "cannot write to `{RECORDS}`, where `destroy` finds what to undo: {err}. Nothing \
                 was generated"
            ))
        })?;
        read_record(&record_path(&self.root, generator, name)).map(|_| ())
    }

    /// Records what changed since `self` as the work of `generator`.
    ///
    /// `format` gets the files the run wrote or changed, without the ones that the app keeps in a
    /// layout of its own, and runs between the two
    /// looks at the app: the wiring is compared
    /// before it, so that lines it moves in the app's own code are not taken
    /// for generated ones, and the new files after it.
    ///
    /// # Errors
    ///
    /// When a file cannot be read, or the record cannot be written.
    pub fn record(
        self,
        generator: &str,
        name: Option<&str>,
        format: impl FnOnce(&[String]),
    ) -> Result<()> {
        let generated = Self::take(&self.root)?;
        let touched: Vec<String> = generated
            .files
            .iter()
            .filter(|(file, after)| self.files.get(*file) != Some(*after))
            .map(|(file, _)| file.clone())
            .collect();
        format(&crate::format::kept_tidy(
            &self.root,
            touched,
            &self.files,
        ));

        let path = record_path(&self.root, generator, name);
        let mut record = read_record(&path)?.unwrap_or_default();
        for (file, after) in &generated.files {
            match self.files.get(file) {
                None if is_shared(file) => {
                    let (own, rest): (Vec<&str>, Vec<&str>) = after
                        .lines()
                        .partition(|line| is_list(file) && declared(line).is_some());
                    record.shared.insert(file.clone(), digest(&rest.concat()));
                    if !own.is_empty() {
                        let hunks = own.into_iter().map(Hunk::line);
                        record
                            .changed
                            .entry(file.clone())
                            .or_default()
                            .extend(hunks);
                    }
                }
                None => {
                    let formatted = fs::read_to_string(self.root.join(file))?;
                    record.created.insert(file.clone(), digest(&formatted));
                }
                // rustfmt drops the empty lines a file starts with.
                Some(before) if before.trim().is_empty() && !before.is_empty() => {
                    if before != after {
                        let own = |text: &str| text.lines().map(ToString::to_string).collect();
                        record.changed.entry(file.clone()).or_default().push(Hunk {
                            removed: own(before),
                            added: own(after.trim_start()),
                        });
                    }
                }
                Some(before) if before != after => {
                    record
                        .changed
                        .entry(file.clone())
                        .or_default()
                        .extend(diff(before, after));
                }
                Some(_) => {}
            }
        }
        if record.is_empty() {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        record.write(&path)
    }
}

/// The files `destroy` would delete, for a check before it does.
///
/// # Errors
///
/// When there is no record of the run.
pub fn created_by(
    root: &Path,
    generator: &str,
    name: Option<&str>,
) -> std::result::Result<Vec<String>, DestroyError> {
    Ok(find_record(root, generator, name)?
        .1
        .created
        .into_keys()
        .collect())
}

/// Undoes `generate <generator> <name>`: deletes the files it created and
/// takes its lines out of the files it changed.
///
/// What it created for every run, such as `src/jobs/mod.rs`, goes with the last one that needs it.
///
/// # Errors
///
/// [`DestroyError::Edited`], with nothing changed, when a file is not as the
/// generator left it and `force` is off.
pub fn destroy(
    root: &Path,
    generator: &str,
    name: Option<&str>,
    force: bool,
) -> std::result::Result<Destroyed, DestroyError> {
    let (path, record) = find_record(root, generator, name)?;
    let mut others = other_records(root, &path)?;
    if let Some(needed) = needed_by_another(generator, &record, &others) {
        return Err(needed);
    }

    let mut done = Destroyed::default();
    let mut edited = Vec::new();
    for (file, written) in &record.created {
        // A file the app has deleted already needs nothing.
        if let Ok(now) = fs::read_to_string(root.join(file)) {
            if digest(&now) != *written {
                edited.push(file.clone());
            }
            done.deleted.push(file.clone());
        }
    }
    let mut writes = BTreeMap::new();
    // The deepest folder first: whether its list goes decides on its line in the one above.
    let (mut parents, rest): (Vec<_>, Vec<_>) = record
        .changed
        .iter()
        .partition(|(file, _)| declared_list(file, "").is_some());
    parents.sort_by_key(|(file, _)| std::cmp::Reverse(file.matches('/').count()));
    for (file, hunks) in rest {
        // The first mailer sets the mails up for all of them: that goes with the last one.
        let heir = others
            .iter_mut()
            .find(|(other, ..)| is_settings(file) && is_of(other, generator));
        if let Some((_, heir, touched)) = heir {
            let (own, common) = own_and_common(hunks, name);
            if !common.is_empty() {
                heir.changed
                    .entry(file.clone())
                    .or_default()
                    .splice(0..0, common);
                *touched = true;
            }
            take_out(root, file, &own, name, &mut done, &mut edited, &mut writes);
        } else {
            take_out(root, file, hunks, name, &mut done, &mut edited, &mut writes);
        }
    }

    let files = if record.shared.is_empty() {
        BTreeMap::new()
    } else {
        Snapshot::take(root)?.files
    };
    for file in record.shared.keys() {
        if !parents.iter().any(|(parent, _)| *parent == file) {
            settle(file, &record, &files, &mut others, &mut done, &mut writes);
        }
    }
    for (file, hunks) in parents {
        let mut own = Vec::new();
        for hunk in hunks.iter().flat_map(Hunk::declarations) {
            let list = hunk
                .added
                .last()
                .and_then(|line| declared_list(file, declared(line)?))
                .filter(|list| root.join(list).exists() && !done.deleted.contains(list));
            // The module it declares is still there.
            if let Some(list) = list {
                hand_over(&mut others, &list, &[], |heir| {
                    let hunks = heir.changed.entry(file.clone()).or_default();
                    hunks.insert(0, hunk.clone());
                });
            } else {
                own.push(hunk);
            }
        }
        take_out(root, file, &own, name, &mut done, &mut edited, &mut writes);
        settle(file, &record, &files, &mut others, &mut done, &mut writes);
    }
    if !edited.is_empty() && !force {
        return Err(DestroyError::Edited(edited));
    }
    let types = exported_types(root, &done.deleted)?;
    done.deleted.extend(types);

    carry_out(root, &done, writes, others)?;
    fs::remove_file(&path)?;
    remove_empty_dirs(root, &format!("{RECORDS}/record"));
    Ok(done)
}

/// Every record but the one being undone, and whether it was changed.
type Others = [(PathBuf, Record, bool)];

/// Lets whichever run still needs `file` take it along when it is undone.
fn hand_over(others: &mut Others, file: &str, users: &[String], give: impl Fn(&mut Record)) {
    let heir = others.iter_mut().find(|(_, other, _)| {
        other.changed.contains_key(file)
            || users.iter().any(|user| other.created.contains_key(user))
    });
    if let Some((_, other, touched)) = heir {
        give(other);
        *touched = true;
    }
}

/// Deletes a file that every run shares when nothing is left in it.
fn settle(
    file: &String,
    record: &Record,
    files: &BTreeMap<String, String>,
    others: &mut Others,
    done: &mut Destroyed,
    writes: &mut BTreeMap<String, String>,
) {
    let Some(skeleton) = record.shared.get(file) else {
        return;
    };
    let Some(now) = writes.get(file).or_else(|| files.get(file)) else {
        return;
    };
    let users = users_of(file, files, &done.deleted);
    if digest(now) == *skeleton && users.is_empty() {
        writes.remove(file);
        done.restored.retain(|restored| restored != file);
        done.deleted.push(file.clone());
    } else {
        hand_over(others, file, &users, |heir| {
            heir.shared.insert(file.clone(), skeleton.clone());
        });
    }
}

/// The providers of `generate oauth` share the controller and the table the first one made.
fn needed_by_another(generator: &str, record: &Record, others: &Others) -> Option<DestroyError> {
    const CONTROLLER: &str = "src/controllers/oauth.rs";
    if generator != "oauth" || !record.created.contains_key(CONTROLLER) {
        return None;
    }
    let later = others.iter().find_map(|(path, ..)| {
        let file = path.file_stem()?.to_str()?;
        Some(format!("oauth {}", file.strip_prefix("oauth_")?))
    })?;
    Some(DestroyError::Needed {
        file: CONTROLLER.to_string(),
        later,
    })
}

/// Whether the record at `path` is of a run of `generator`.
fn is_of(path: &Path, generator: &str) -> bool {
    path.file_stem()
        .and_then(|file| file.to_str())
        .and_then(|file| file.strip_prefix(generator))
        .is_some_and(|rest| rest.starts_with('_'))
}

/// Whether `file` has the settings and features of the whole app.
fn is_settings(file: &str) -> bool {
    file == "Cargo.toml" || file.starts_with("config/")
}

/// The TypeScript that `cargo test` exported from the views in `deleted`.
fn exported_types(root: &Path, deleted: &[String]) -> Result<Vec<String>> {
    const BINDINGS: &str = "frontend/src/bindings";
    let views: Vec<&String> = deleted
        .iter()
        .filter(|file| file.starts_with("src/views/"))
        .collect();
    if views.is_empty() || !root.join(BINDINGS).is_dir() {
        return Ok(Vec::new());
    }
    let named = |source: &str| -> Vec<String> {
        source
            .lines()
            .filter_map(|line| {
                let line = line.trim().strip_prefix("pub ")?;
                line.strip_prefix("struct ")
                    .or_else(|| line.strip_prefix("enum "))
            })
            .map(|rest| rest.chars().take_while(|c| c.is_alphanumeric()).collect())
            .collect()
    };
    let mut kept = Vec::new();
    let mut gone = Vec::new();
    for (file, source) in Snapshot::take(root)?.files {
        if views.contains(&&file) {
            gone.extend(named(&source));
        } else if file.starts_with("src/") && source.contains("ts_rs") {
            kept.extend(named(&source));
        }
    }
    Ok(gone
        .into_iter()
        .filter(|name| !kept.contains(name))
        .map(|name| format!("{BINDINGS}/{name}.ts"))
        .filter(|file| {
            fs::read_to_string(root.join(file)).is_ok_and(|source| {
                source
                    .lines()
                    .next()
                    .is_some_and(|line| line.contains("generated by [ts-rs]"))
            })
        })
        .collect())
}

/// Takes `hunks` out of `file`, into `writes`.
fn take_out(
    root: &Path,
    file: &str,
    hunks: &[Hunk],
    name: Option<&str>,
    done: &mut Destroyed,
    edited: &mut Vec<String>,
    writes: &mut BTreeMap<String, String>,
) {
    let Ok(now) = fs::read_to_string(root.join(file)) else {
        return;
    };
    let mut lines: Vec<String> = now.lines().map(str::to_string).collect();
    let mut complete = true;
    // Backwards, so that a hunk built on an earlier one goes first.
    let hunks: Vec<Hunk> = hunks.iter().flat_map(Hunk::declarations).collect();
    for hunk in hunks.iter().rev() {
        complete &= undo(&mut lines, hunk, name);
    }
    if !complete {
        edited.push(file.to_string());
        done.left.push(file.to_string());
    }
    let newline = if now.contains("\r\n") { "\r\n" } else { "\n" };
    let mut updated = lines.join(newline);
    if now.ends_with('\n') && !lines.is_empty() {
        updated.push_str(newline);
    }
    if updated != now {
        done.restored.push(file.to_string());
        writes.insert(file.to_string(), updated);
    }
}

/// Every record but the one at `path`, and whether it was changed.
fn other_records(root: &Path, path: &Path) -> Result<Vec<(PathBuf, Record, bool)>> {
    let mut paths = fs::read_dir(root.join(RECORDS))?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<_>>>()?;
    paths.sort();
    let mut records = Vec::new();
    for other in paths {
        if other != path && other.extension().is_some_and(|ext| ext == "json") {
            records.extend(read_record(&other)?.map(|record| (other, record, false)));
        }
    }
    Ok(records)
}

/// Writes and deletes what [`destroy`] has decided on, and the records that take something over.
fn carry_out(
    root: &Path,
    done: &Destroyed,
    writes: BTreeMap<String, String>,
    others: Vec<(PathBuf, Record, bool)>,
) -> Result<()> {
    for (file, content) in writes {
        fs::write(root.join(file), content)?;
    }
    for file in &done.deleted {
        fs::remove_file(root.join(file))?;
        remove_empty_dirs(root, file);
    }
    for (path, record, touched) in others {
        if touched {
            record.write(&path)?;
        }
    }
    Ok(())
}

/// The hunks that name what is destroyed, and those that are for every run.
fn own_and_common(hunks: &[Hunk], name: Option<&str>) -> (Vec<Hunk>, Vec<Hunk>) {
    hunks
        .iter()
        .cloned()
        .partition(|hunk| hunk.added.iter().any(|line| mentions(line, name)))
}

/// The files that use the view `file`, by the name a view is extended by.
fn users_of(file: &str, files: &BTreeMap<String, String>, deleted: &[String]) -> Vec<String> {
    let Some(view) = file.strip_prefix("assets/views/") else {
        return Vec::new();
    };
    files
        .iter()
        .filter(|(user, content)| {
            // Notes and tools may name a view; they do not render it.
            let is_note = user.rsplit_once('.').is_some_and(|(_, kind)| kind == "md");
            let renders = !user.starts_with('.') && !is_note;
            renders && *user != file && !deleted.contains(user) && content.contains(view)
        })
        .map(|(user, _)| user.clone())
        .collect()
}

/// Removes the folders above `file` that are empty now, up to the root.
fn remove_empty_dirs(root: &Path, file: &str) {
    let mut dir = Path::new(file).parent();
    while let Some(current) = dir.filter(|dir| !dir.as_os_str().is_empty()) {
        // `remove_dir` refuses a folder with anything in it.
        if fs::remove_dir(root.join(current)).is_err() {
            break;
        }
        dir = current.parent();
    }
}

fn read_tree(root: &Path, dir: &Path, files: &mut BTreeMap<String, String>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if !SKIPPED.iter().any(|skipped| entry.file_name() == *skipped) {
                read_tree(root, &path, files)?;
            }
        } else if kind.is_file() && entry.metadata()?.len() <= MAX_SIZE {
            // Anything but text was not generated.
            if let (Ok(content), Ok(relative)) =
                (fs::read_to_string(&path), path.strip_prefix(root))
            {
                files.insert(relative.to_string_lossy().replace('\\', "/"), content);
            }
        }
    }
    Ok(())
}

/// The name as records spell it: `Post`, `posts` and `post` are one model, `User` and `UserMailer`
/// one mailer. The other generators take the name as it is: `sweep` and `sweeps` are two jobs.
fn canonical(generator: &str, name: &str) -> String {
    let name = name.replace(['/', ':', '.'], "_").to_snake_case();
    let name = name
        .strip_suffix(&format!("_{generator}"))
        .unwrap_or(&name)
        .to_string();
    if ["model", "scaffold"].contains(&generator) {
        name.to_singular()
    } else {
        name
    }
}

fn record_path(root: &Path, generator: &str, name: Option<&str>) -> PathBuf {
    let file = name.map_or_else(
        || generator.to_string(),
        |name| format!("{generator}_{}", canonical(generator, name)),
    );
    root.join(RECORDS).join(format!("{file}.json"))
}

fn read_record(path: &Path) -> Result<Option<Record>> {
    match fs::read_to_string(path) {
        Ok(content) => serde_json::from_str(&content)
            .map(Some)
            .map_err(|err| Error::Message(format!("cannot read {}: {err}", path.display()))),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn find_record(
    root: &Path,
    generator: &str,
    name: Option<&str>,
) -> std::result::Result<(PathBuf, Record), DestroyError> {
    let path = record_path(root, generator, name);
    let record = read_record(&path)?.ok_or_else(|| DestroyError::NotGenerated {
        generator: generator.to_string(),
        name: name.map(str::to_string),
    })?;
    Ok((path, record))
}

/// Whether a created file serves every later run and not only this one: the
/// `mod.rs` that lists the jobs, the layout of all mails.
fn is_shared(file: &str) -> bool {
    is_list(file) || file.contains("/layouts/")
}

/// Whether a file lists the modules of a folder.
fn is_list(file: &str) -> bool {
    file.ends_with("/mod.rs") || (file.starts_with("tests/") && file.ends_with("/main.rs"))
}

/// The module a line declares.
fn declared(line: &str) -> Option<&str> {
    let line = line.trim();
    let line = line.strip_prefix("pub ").unwrap_or(line);
    line.strip_prefix("mod ")?.strip_suffix(';')
}

/// The list of the folder `module`, for a file that declares folders.
fn declared_list(file: &str, module: &str) -> Option<String> {
    let folder = match file {
        "src/lib.rs" => "src",
        "tests/mod.rs" => "tests",
        // These have a folder for each namespace.
        _ if file.starts_with("src/controllers/") || file.starts_with("tests/requests/") => {
            file.strip_suffix("/mod.rs")?
        }
        _ => return None,
    };
    Some(format!("{folder}/{module}/mod.rs"))
}

/// Whether a line is about the thing called `name`.
fn mentions(line: &str, name: Option<&str>) -> bool {
    let Some(name) = name else { return false };
    // `admin/posts` is `admin::posts` in code.
    let parts: Vec<String> = name.split('/').map(ToSnakeCase::to_snake_case).collect();
    if parts.len() > 1 && line.contains(&parts.join("::")) {
        return true;
    }
    let snake = name.to_snake_case();
    let singular = snake.to_singular();
    let plural = snake.to_plural();
    [
        singular.to_upper_camel_case(),
        plural.to_upper_camel_case(),
        singular,
        plural,
        snake,
    ]
    .iter()
    .any(|word| line.contains(word.as_str()))
}

/// Line comparison that `cargo fmt` does not disturb: it moves spaces, line
/// breaks and trailing commas.
fn normal(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != ',')
        .collect()
}

/// 64-bit FNV-1a over [`normal`] text. It has to tell an edit from none, and
/// be the same in every build.
fn digest(content: &str) -> String {
    let hash = normal(content)
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// Takes one hunk back out. `false` when its lines are not there any more.
fn undo(lines: &mut Vec<String>, hunk: &Hunk, name: Option<&str>) -> bool {
    if let Some((start, end)) = find(lines, &hunk.added) {
        lines.splice(start..end, hunk.removed.iter().cloned());
        return true;
    }
    if undo_within_line(lines, hunk) {
        return true;
    }
    // A later run may have written among these lines, or `cargo fmt` sorted
    // them: take out the ones that are about this thing, one by one.
    let own: Vec<&String> = hunk
        .added
        .iter()
        .filter(|line| mentions(line, name))
        .collect();
    let mut left = lines.clone();
    for line in &own {
        match find(&left, std::slice::from_ref(*line)) {
            Some((start, end)) if is_balanced(&left[start..end]) => {
                left.drain(start..end);
            }
            _ => return false,
        }
    }
    if own.is_empty() {
        return false;
    }
    *lines = left;
    true
}

/// Takes back what a run wrote into one line, such as a feature in a list, when later runs wrote
/// into the same line.
fn undo_within_line(lines: &mut [String], hunk: &Hunk) -> bool {
    let ([before], [after]) = (&hunk.removed[..], &hunk.added[..]) else {
        return false;
    };
    let Some((key, _)) = before.split_once('=') else {
        return false;
    };
    let words = |line: &str| -> Vec<String> {
        line.split('"')
            .skip(1)
            .step_by(2)
            .map(ToString::to_string)
            .collect()
    };
    let (old, new) = (words(before), words(after));
    let added: Vec<String> = new.into_iter().filter(|word| !old.contains(word)).collect();
    let Some(line) = lines.iter_mut().find(|line| {
        line.split_once('=')
            .is_some_and(|(other, _)| other.trim() == key.trim())
            && added
                .iter()
                .all(|word| line.contains(&format!("\"{word}\"")))
    }) else {
        return false;
    };
    let mut left = line.clone();
    for word in &added {
        let quoted = format!("\"{word}\"");
        let Some(at) = [format!(", {quoted}"), format!("{quoted}, "), quoted]
            .into_iter()
            .find(|part| left.contains(part))
        else {
            return false;
        };
        left = left.replacen(&at, "", 1);
    }
    if added.is_empty() {
        return false;
    }
    *line = left;
    true
}

/// The last run of whole lines that reads as `wanted`.
fn find(lines: &[String], wanted: &[String]) -> Option<(usize, usize)> {
    let target = normal(&wanted.concat());
    if target.is_empty() {
        // Only blank lines: they are not worth a conflict.
        return Some((lines.len(), lines.len()));
    }
    let normal_lines: Vec<String> = lines.iter().map(|line| normal(line)).collect();
    (0..lines.len()).rev().find_map(|start| {
        if normal_lines[start].is_empty() {
            return None;
        }
        let mut rest = target.as_str();
        for (offset, line) in normal_lines[start..].iter().enumerate() {
            rest = rest.strip_prefix(line.as_str())?;
            if rest.is_empty() {
                // Blank lines that came with the lines go with them.
                let leading = wanted.iter().take_while(|l| normal(l).is_empty()).count();
                let trailing = wanted
                    .iter()
                    .rev()
                    .take_while(|l| normal(l).is_empty())
                    .count();
                let mut end = start + offset + 1;
                let mut from = start;
                for _ in 0..leading {
                    if from > 0 && normal_lines[from - 1].is_empty() {
                        from -= 1;
                    }
                }
                for _ in 0..trailing {
                    if normal_lines.get(end).is_some_and(String::is_empty) {
                        end += 1;
                    }
                }
                return Some((from, end));
            }
        }
        None
    })
}

/// Whether every bracket opened in `lines` is closed there.
fn is_balanced(lines: &[String]) -> bool {
    let mut open = Vec::new();
    for c in lines.iter().flat_map(|line| line.chars()) {
        match c {
            '(' | '[' | '{' => open.push(c),
            ')' | ']' | '}' => {
                let expected = match c {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                if open.pop() != Some(expected) {
                    return false;
                }
            }
            _ => {}
        }
    }
    open.is_empty()
}

/// The places where `after` differs from `before`, by longest common
/// subsequence of lines.
fn diff(before: &str, after: &str) -> Vec<Hunk> {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);

    // `common[i][j]`: the longest common subsequence of a[i..] and b[j..].
    let mut common = vec![vec![0_u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i][j] = if a[i] == b[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }

    let (mut i, mut j) = (0, 0);
    let mut hunks = Vec::new();
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let (from_i, from_j) = (i, j);
        while (i < a.len() || j < b.len()) && !(i < a.len() && j < b.len() && a[i] == b[j]) {
            if j >= b.len() || (i < a.len() && common[i + 1][j] >= common[i][j + 1]) {
                i += 1;
            } else {
                j += 1;
            }
        }
        let owned = |lines: &[&str]| lines.iter().map(|line| (*line).to_string()).collect();
        let removed: Vec<String> = owned(&a[from_i..i]);
        let added = if removed.is_empty() {
            whole_lines(&new, head + from_j, head + j)
        } else {
            owned(&b[from_j..j])
        };
        hunks.push(Hunk { removed, added });
    }
    hunks
}

/// The added lines `new[start..end]`. Where equal lines around them leave a
/// choice of which were added (`}` before or `}` after), the one that is a
/// whole item: its brackets close.
fn whole_lines(new: &[&str], start: usize, end: usize) -> Vec<String> {
    let owned = |start: usize, end: usize| -> Vec<String> {
        new[start..end]
            .iter()
            .map(|line| (*line).to_string())
            .collect()
    };
    let up = (1..=start)
        .take_while(|by| new[start - by] == new[end - by])
        .count();
    let down = (0..new.len() - end)
        .take_while(|by| new[start + by] == new[end + by])
        .count();
    (start - up..=start + down)
        .rev()
        .map(|from| owned(from, from + end - start))
        .find(|lines| is_balanced(lines))
        .unwrap_or_else(|| owned(start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "impl Hooks for App {\n    fn tasks() {\n        // tasks\n    }\n}\n";

    fn app() -> tree_fs::Tree {
        tree_fs::TreeBuilder::default()
            .drop(true)
            .add("src/app.rs", APP)
            .add("src/models/mod.rs", "pub mod user;\n")
            .create()
            .unwrap()
    }

    fn write(root: &Path, file: &str, content: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn read(root: &Path, file: &str) -> String {
        fs::read_to_string(root.join(file)).unwrap()
    }

    /// Stands in for `generate job <name>`: the first one adds `fn jobs`.
    fn generate_job(root: &Path, name: &str) {
        let before = Snapshot::take(root).unwrap();
        write(
            root,
            &format!("src/jobs/{name}_job.rs"),
            "pub struct  Job;\n",
        );
        let list = fs::read_to_string(root.join("src/jobs/mod.rs"))
            .unwrap_or_else(|_| "//! Jobs\n".to_string());
        write(
            root,
            "src/jobs/mod.rs",
            &format!("{list}pub mod {name}_job;\n"),
        );
        let app = read(root, "src/app.rs");
        let line = format!("        jobs.register::<{name}_job::Job>();\n");
        let app = if app.contains("fn jobs") {
            app.replace("    fn jobs() {\n", &format!("    fn jobs() {{\n{line}"))
        } else {
            app.replace(
                "    }\n}\n",
                &format!("    }}\n\n    fn jobs() {{\n{line}    }}\n}}\n"),
            )
        };
        write(root, "src/app.rs", &app);
        before
            .record("job", Some(name), |_| {
                write(
                    root,
                    &format!("src/jobs/{name}_job.rs"),
                    "pub struct Job;\n",
                );
            })
            .unwrap();
    }

    #[test]
    fn it_leaves_the_app_as_it_was() {
        let tree = app();
        let root = &tree.root;
        let before = Snapshot::take(root).unwrap().files;
        let snapshot = Snapshot::take(root).unwrap();
        write(root, "src/models/post.rs", "pub struct Post;\n");
        write(root, "assets/views/posts/index.html", "<h1>Posts</h1>\n");
        write(root, "src/models/mod.rs", "pub mod user;\npub mod post;\n");
        snapshot.record("model", Some("post"), |_| {}).unwrap();
        assert!(root.join(".loco/generated/model_post.json").exists());

        let done = destroy(root, "model", Some("Posts"), false).unwrap();
        assert_eq!(
            done.deleted,
            ["assets/views/posts/index.html", "src/models/post.rs"]
        );
        assert_eq!(done.restored, ["src/models/mod.rs"]);
        assert_eq!(Snapshot::take(root).unwrap().files, before);
        assert!(!root.join("assets").exists(), "empty folders go");
        assert!(!root.join(".loco").exists());
        assert!(matches!(
            destroy(root, "model", Some("post"), false),
            Err(DestroyError::NotGenerated { .. })
        ));
    }

    #[test]
    fn what_a_later_run_added_stays() {
        for first in ["mail", "sweep"] {
            let tree = app();
            let root = &tree.root;
            generate_job(root, "mail");
            generate_job(root, "sweep");
            let other = if first == "mail" { "sweep" } else { "mail" };

            destroy(root, "job", Some(first), false).unwrap();
            assert!(!root.join(format!("src/jobs/{first}_job.rs")).exists());
            let list = read(root, "src/jobs/mod.rs");
            assert_eq!(list, format!("//! Jobs\npub mod {other}_job;\n"));
            let app = read(root, "src/app.rs");
            assert!(!app.contains(&format!("{first}_job")), "{app}");
            assert!(app.contains(&format!("register::<{other}_job::Job>")));
            assert!(is_balanced(&[app]));
        }
    }

    /// Stands in for `generate mailer <name>` in an app without mailers.
    fn generate_mailer(root: &Path, name: &str) {
        let before = Snapshot::take(root).unwrap();
        write(
            root,
            "assets/views/layouts/mailer.html.tera",
            "<html></html>\n",
        );
        write(
            root,
            &format!("assets/views/{name}/hello.html.tera"),
            "{% extends \"layouts/mailer.html.tera\" %}\n",
        );
        let list = fs::read_to_string(root.join("src/mailers/mod.rs")).unwrap_or_default();
        if list.is_empty() {
            let lib = read(root, "src/lib.rs");
            write(root, "src/lib.rs", &format!("{lib}pub mod mailers;\n"));
        }
        write(
            root,
            "src/mailers/mod.rs",
            &format!("{list}pub mod {name};\n"),
        );
        write(root, &format!("src/mailers/{name}.rs"), "pub struct M;\n");
        before.record("mailer", Some(name), |_| {}).unwrap();
    }

    #[test]
    fn what_the_runs_share_goes_with_the_last_one() {
        for order in [["digest", "news"], ["news", "digest"]] {
            let tree = app();
            let root = &tree.root;
            write(root, "src/lib.rs", "pub mod app;\n");
            let before = Snapshot::take(root).unwrap().files;
            generate_mailer(root, "digest");
            generate_mailer(root, "news");

            destroy(root, "mailer", Some(order[0]), false).unwrap();
            assert_eq!(read(root, "src/lib.rs"), "pub mod app;\npub mod mailers;\n");
            assert_eq!(
                read(root, "src/mailers/mod.rs"),
                format!("pub mod {};\n", order[1])
            );
            assert!(root.join("assets/views/layouts/mailer.html.tera").exists());

            destroy(root, "mailer", Some(order[1]), false).unwrap();
            assert_eq!(Snapshot::take(root).unwrap().files, before);
        }
    }

    #[test]
    fn a_shared_file_the_app_uses_stays() {
        let tree = app();
        let root = &tree.root;
        write(root, "src/lib.rs", "pub mod app;\n");
        generate_mailer(root, "digest");
        write(
            root,
            "src/mailers/mod.rs",
            "pub mod digest;\npub mod mine;\n",
        );
        write(
            root,
            "assets/views/mine/a.html.tera",
            "{% extends \"layouts/mailer.html.tera\" %}\n",
        );

        destroy(root, "mailer", Some("digest"), false).unwrap();
        assert_eq!(read(root, "src/mailers/mod.rs"), "pub mod mine;\n");
        assert_eq!(read(root, "src/lib.rs"), "pub mod app;\npub mod mailers;\n");
        assert!(root.join("assets/views/layouts/mailer.html.tera").exists());
    }

    #[test]
    fn an_edited_file_is_kept_unless_forced() {
        let tree = app();
        let root = &tree.root;
        generate_job(root, "mail");
        write(
            root,
            "src/jobs/mail_job.rs",
            "pub struct Job { mine: u8 }\n",
        );
        let before = Snapshot::take(root).unwrap().files;

        let Err(DestroyError::Edited(files)) = destroy(root, "job", Some("mail"), false) else {
            panic!("destroyed an edited file");
        };
        assert_eq!(files, ["src/jobs/mail_job.rs"]);
        assert_eq!(Snapshot::take(root).unwrap().files, before);

        destroy(root, "job", Some("mail"), true).unwrap();
        assert!(!root.join("src/jobs/mail_job.rs").exists());
        assert_eq!(read(root, "src/app.rs"), APP);
    }

    #[test]
    fn edited_wiring_is_named_and_formatting_is_not_an_edit() {
        let tree = app();
        let root = &tree.root;
        generate_job(root, "mail");
        let app = read(root, "src/app.rs");

        write(
            root,
            "src/app.rs",
            &app.replace("jobs.register::<", "jobs.add::<"),
        );
        assert!(matches!(
            destroy(root, "job", Some("mail"), false),
            Err(DestroyError::Edited(files)) if files == ["src/app.rs"]
        ));

        write(
            root,
            "src/app.rs",
            &app.replace(
                "register::<mail_job::Job>()",
                "register::<\n   mail_job::Job,\n >()",
            ),
        );
        destroy(root, "job", Some("mail"), false).unwrap();
        assert_eq!(read(root, "src/app.rs"), APP);
    }

    /// Every run sets up what the first of its kind needs, in one line of `Cargo.toml`.
    fn generate_with_settings(root: &Path, generator: &str, name: &str) {
        let before = Snapshot::take(root).unwrap();
        write(
            root,
            &format!("src/{generator}_{name}.rs"),
            "pub struct M;\n",
        );
        let cargo = read(root, "Cargo.toml");
        if !cargo.contains(&format!("\"{generator}\"")) {
            let cargo = cargo.replace("\"] }", &format!("\", \"{generator}\"] }}"));
            write(root, "Cargo.toml", &cargo);
            let yaml = read(root, "config/test.yaml");
            write(
                root,
                "config/test.yaml",
                &format!("{yaml}{generator}:\n  on: true\n"),
            );
        }
        before.record(generator, Some(name), |_| {}).unwrap();
    }

    fn app_with_settings() -> tree_fs::Tree {
        tree_fs::TreeBuilder::default()
            .drop(true)
            .add(
                "Cargo.toml",
                "[workspace.dependencies]\nloco-rs = { version = \"2\" }\n\n[dependencies]\nloco-rs = { features = [\"cli\"] }\n",
            )
            .add("config/test.yaml", "a: 1\n")
            .create()
            .unwrap()
    }

    #[test]
    fn what_the_first_run_set_up_goes_with_the_last_of_its_kind() {
        for order in [["ping", "pong"], ["pong", "ping"]] {
            let tree = app_with_settings();
            let root = &tree.root;
            let before = Snapshot::take(root).unwrap().files;
            generate_with_settings(root, "notifier", "ping");
            generate_with_settings(root, "notifier", "pong");

            destroy(root, "notifier", Some(order[0]), false).unwrap();
            assert!(read(root, "Cargo.toml").contains("\"notifier\""));
            assert!(read(root, "config/test.yaml").contains("notifier:"));
            destroy(root, "notifier", Some(order[1]), false).unwrap();
            assert_eq!(Snapshot::take(root).unwrap().files, before);
        }
    }

    #[test]
    fn a_line_several_runs_wrote_into_comes_back() {
        for order in [["notifier", "oauth"], ["oauth", "notifier"]] {
            let tree = app_with_settings();
            let root = &tree.root;
            let before = Snapshot::take(root).unwrap().files;
            generate_with_settings(root, "notifier", "x");
            generate_with_settings(root, "oauth", "x");
            destroy(root, order[0], Some("x"), false).unwrap();
            assert!(read(root, "Cargo.toml").contains(&format!("[\"cli\", \"{}\"]", order[1])));
            destroy(root, order[1], Some("x"), false).unwrap();
            assert_eq!(Snapshot::take(root).unwrap().files, before);
        }
    }

    #[test]
    fn the_provider_the_others_need_goes_last() {
        let tree = app();
        let root = &tree.root;
        let before = Snapshot::take(root).unwrap();
        write(root, "src/controllers/oauth.rs", "pub fn start() {}\n");
        before.record("oauth", Some("github"), |_| {}).unwrap();
        let before = Snapshot::take(root).unwrap();
        write(root, "src/app.rs", &format!("{APP}// google\n"));
        before.record("oauth", Some("google"), |_| {}).unwrap();

        for force in [false, true] {
            let error = destroy(root, "oauth", Some("github"), force).unwrap_err();
            assert!(error.to_string().contains("oauth google"), "{error}");
        }
        destroy(root, "oauth", Some("google"), false).unwrap();
        destroy(root, "oauth", Some("github"), false).unwrap();
        assert!(!root.join("src/controllers").exists());
    }

    #[test]
    fn two_jobs_that_differ_by_an_s_are_two() {
        let tree = app();
        let root = &tree.root;
        generate_job(root, "sweep");
        generate_job(root, "sweeps");
        destroy(root, "job", Some("sweeps"), false).unwrap();
        assert!(root.join("src/jobs/sweep_job.rs").exists());
        assert!(!root.join("src/jobs/sweeps_job.rs").exists());
    }

    #[test]
    fn windows_line_ends_stay() {
        let tree = app();
        let root = &tree.root;
        let crlf = APP.replace('\n', "\r\n");
        write(root, "src/app.rs", &crlf);
        let before = Snapshot::take(root).unwrap();
        write(root, "src/app.rs", &format!("{crlf}// line of a run\n"));
        before.record("task", Some("run"), |_| {}).unwrap();
        destroy(root, "task", Some("run"), false).unwrap();
        assert_eq!(read(root, "src/app.rs"), crlf);
    }

    #[test]
    fn a_file_with_one_empty_line_keeps_it() {
        let tree = app();
        let root = &tree.root;
        write(root, "src/data/mod.rs", "\n");
        let before = Snapshot::take(root).unwrap();
        write(root, "src/data/mod.rs", "\npub mod cities;\n");
        let formatted = |_: &[String]| write(root, "src/data/mod.rs", "pub mod cities;\n");
        before.record("data", Some("cities"), formatted).unwrap();
        destroy(root, "data", Some("cities"), false).unwrap();
        assert_eq!(read(root, "src/data/mod.rs"), "\n");
    }

    #[test]
    fn a_note_about_a_layout_does_not_keep_it() {
        let tree = app();
        let root = &tree.root;
        write(root, "src/lib.rs", "pub mod app;\n");
        write(root, "NOTES.md", "Edit layouts/mailer.html.tera\n");
        write(root, ".claude/skills/a.txt", "layouts/mailer.html.tera\n");
        let before = Snapshot::take(root).unwrap().files;
        generate_mailer(root, "digest");
        destroy(root, "mailer", Some("digest"), false).unwrap();
        assert_eq!(Snapshot::take(root).unwrap().files, before);
    }

    #[test]
    fn the_types_exported_from_a_view_go_with_it() {
        const TS: &str = "// This file was generated by [ts-rs](https://x). Do not edit.\n";
        let tree = app();
        let root = &tree.root;
        write(root, "frontend/src/bindings/Pager.ts", TS);
        let before = Snapshot::take(root).unwrap();
        write(
            root,
            "src/views/posts.rs",
            "use ts_rs::TS;\npub struct PostView {\n}\npub enum Mine {}\n",
        );
        before.record("scaffold", Some("post"), |_| {}).unwrap();
        write(root, "frontend/src/bindings/PostView.ts", TS);
        write(
            root,
            "frontend/src/bindings/Mine.ts",
            "export type Mine = 1\n",
        );

        destroy(root, "scaffold", Some("post"), false).unwrap();
        let left: Vec<String> = Snapshot::take(root)
            .unwrap()
            .files
            .into_keys()
            .filter(|file| file.starts_with("frontend"))
            .collect();
        assert_eq!(
            left,
            [
                "frontend/src/bindings/Mine.ts",
                "frontend/src/bindings/Pager.ts"
            ]
        );
    }

    #[test]
    fn a_run_that_cannot_be_recorded_does_not_start() {
        let tree = app();
        let root = &tree.root;
        let before = Snapshot::take(root).unwrap();
        before.can_record("job", Some("mail")).unwrap();
        assert!(!root.join(".loco").exists());

        write(root, ".loco", "a file\n");
        let error = before.can_record("job", Some("mail")).unwrap_err();
        assert!(
            error.to_string().contains("Nothing was generated"),
            "{error}"
        );
    }

    #[test]
    fn a_replaced_line_comes_back() {
        let hunks = diff("a\nfeatures = []\nz\n", "a\nfeatures = [\"x\"]\nz\n");
        assert_eq!(
            hunks,
            [Hunk {
                removed: vec!["features = []".to_string()],
                added: vec!["features = [\"x\"]".to_string()],
            }]
        );
        let mut lines = vec!["features = [\"x\"]".to_string()];
        assert!(undo(&mut lines, &hunks[0], None));
        assert_eq!(lines, ["features = []"]);
    }

    #[test]
    fn modules_that_rustfmt_sorted_go_with_their_attributes() {
        let tree = app();
        let root = &tree.root;
        write(root, "tests/requests/mod.rs", "mod home;\nmod pages;\n");
        write(root, "Cargo.toml", "[package]\nedition = \"2021\"\n");
        let before = Snapshot::take(root).unwrap();
        let list = "mod home;\nmod pages;\n#[allow(dead_code)]\nmod prepare_data;\nmod \
                    passwords;\nmod sessions;\n";
        write(root, "tests/requests/mod.rs", list);
        before
            .record("authentication", None, |files| {
                crate::format::files(root, files);
            })
            .unwrap();
        let sorted = "mod home;\nmod pages;\nmod passwords;\n#[allow(dead_code)]\nmod \
                      prepare_data;\nmod sessions;\n";
        assert_eq!(read(root, "tests/requests/mod.rs"), sorted);

        destroy(root, "authentication", None, false).unwrap();
        assert_eq!(
            read(root, "tests/requests/mod.rs"),
            "mod home;\nmod pages;\n"
        );
    }

    #[test]
    fn a_file_the_app_lays_out_its_own_way_is_not_formatted() {
        let tree = app();
        let root = &tree.root;
        let own = "// The one everybody looks for goes first.\npub mod user;\npub mod session;\n";
        write(root, "src/models/mod.rs", own);
        let before = Snapshot::take(root).unwrap();
        write(root, "src/models/mod.rs", &format!("{own}pub mod post;\n"));
        write(root, "src/models/post.rs", "pub struct  Post ;\n");
        before
            .record("model", Some("post"), |files| {
                crate::format::files(root, files);
            })
            .unwrap();
        assert_eq!(
            read(root, "src/models/mod.rs"),
            format!("{own}pub mod post;\n")
        );
        assert_eq!(read(root, "src/models/post.rs"), "pub struct Post;\n");

        destroy(root, "model", Some("post"), false).unwrap();
        assert_eq!(read(root, "src/models/mod.rs"), own);
    }

    #[test]
    fn an_override_is_undone() {
        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let root = &tree.root;
        let templates = root.join(crate::template::DEFAULT_LOCAL_TEMPLATE);
        let before = Snapshot::take(root).unwrap();
        crate::copy_template(Path::new("task"), &templates).unwrap();
        before.record("override", Some("task"), |_| {}).unwrap();
        assert!(templates.join("task/task.t").exists());

        destroy(root, "override", Some("task"), false).unwrap();
        assert!(!templates.exists());
    }
}
