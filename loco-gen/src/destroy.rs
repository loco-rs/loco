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

    /// Records what changed since `self` as the work of `generator`.
    ///
    /// `format` runs between the two looks at the app: the wiring is compared
    /// before it, so that lines it moves in the app's own code are not taken
    /// for generated ones, and the new files after it.
    ///
    /// # Errors
    ///
    /// When a file cannot be read, or the record cannot be written.
    pub fn record(self, generator: &str, name: Option<&str>, format: impl FnOnce()) -> Result<()> {
        let generated = Self::take(&self.root)?;
        format();

        let path = record_path(&self.root, generator, name);
        let mut record = read_record(&path)?.unwrap_or_default();
        for (file, after) in &generated.files {
            match self.files.get(file) {
                None if is_shared(file, generator, name) => {
                    let own: Vec<Hunk> = after
                        .lines()
                        .filter(|line| mentions(line, name))
                        .map(|line| Hunk {
                            removed: Vec::new(),
                            added: vec![line.to_string()],
                        })
                        .collect();
                    if !own.is_empty() {
                        record.changed.entry(file.clone()).or_default().extend(own);
                    }
                }
                None => {
                    let formatted = fs::read_to_string(self.root.join(file))?;
                    record.created.insert(file.clone(), digest(&formatted));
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
        if record.created.is_empty() && record.changed.is_empty() {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(&record).map_err(Error::msg)?;
        fs::write(path, json + "\n")?;
        Ok(())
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
    let mut writes = Vec::new();
    for (file, hunks) in &record.changed {
        let Ok(now) = fs::read_to_string(root.join(file)) else {
            continue;
        };
        let mut lines: Vec<String> = now.lines().map(str::to_string).collect();
        let mut complete = true;
        // Backwards, so that a hunk built on an earlier one goes first.
        for hunk in hunks.iter().rev() {
            complete &= undo(&mut lines, hunk, name);
        }
        if !complete {
            edited.push(file.clone());
            done.left.push(file.clone());
        }
        let mut updated = lines.join("\n");
        if now.ends_with('\n') && !updated.is_empty() {
            updated.push('\n');
        }
        if updated != now {
            done.restored.push(file.clone());
            writes.push((file, updated));
        }
    }
    if !edited.is_empty() && !force {
        return Err(DestroyError::Edited(edited));
    }

    for (file, content) in writes {
        fs::write(root.join(file), content)?;
    }
    for file in &done.deleted {
        fs::remove_file(root.join(file))?;
        remove_empty_dirs(root, file);
    }
    fs::remove_file(&path)?;
    remove_empty_dirs(root, &format!("{RECORDS}/record"));
    Ok(done)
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

/// The name as records spell it: `Post`, `posts` and `post` are one model,
/// `User` and `UserMailer` one mailer.
fn canonical(generator: &str, name: &str) -> String {
    let name = name.replace(['/', ':', '.'], "_").to_snake_case();
    let name = name
        .strip_suffix(&format!("_{generator}"))
        .unwrap_or(&name)
        .to_string();
    if generator == "migration" {
        name
    } else {
        name.to_singular()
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

/// Whether a created file serves every later run of the generator and not only
/// this one: the `mod.rs` that lists the jobs, the layout of all mails.
fn is_shared(file: &str, generator: &str, name: Option<&str>) -> bool {
    let whole_app = matches!(generator, "oauth" | "deployment");
    !whole_app && name.is_some() && (file.ends_with("/mod.rs") || file.contains("/layouts/"))
}

/// Whether a line is about the thing called `name`.
fn mentions(line: &str, name: Option<&str>) -> bool {
    let Some(name) = name else { return false };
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
            .record("job", Some(name), || {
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
        snapshot.record("model", Some("post"), || {}).unwrap();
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
}
