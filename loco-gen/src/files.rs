//! The app's files as a generator sees them: what is on disk, under what the
//! generator has written so far.
//!
//! A generator touches many files, and any step can fail: a list to add to is
//! not there, a template does not render. Inside [`transaction`] every write is
//! held in memory, later steps read what earlier ones wrote, and the app's
//! directory changes only when all of it worked and every Rust file still
//! parses. Outside of one, writes go straight to disk.
//!
//! Files with Windows line endings are read with `\n` and written back as they
//! were.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use crate::rrgen::Error;

#[derive(Default)]
struct Plan {
    files: BTreeMap<PathBuf, String>,
    /// Progress lines, held back until the files are there.
    lines: Vec<String>,
}

thread_local! {
    static PLAN: RefCell<Option<Plan>> = const { RefCell::new(None) };
}

/// Runs `work` and writes the files it wrote, all of them or none.
///
/// Inside another transaction this only runs `work`: the outer one decides.
///
/// # Errors
///
/// When `work` fails, a file would no longer parse, or a write fails.
pub fn transaction<T, E: From<Error>>(
    work: impl FnOnce() -> std::result::Result<T, E>,
) -> std::result::Result<T, E> {
    /// Drops the plan when `work` panics too, or the thread would keep it.
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            PLAN.set(None);
        }
    }

    if PLAN.with_borrow(Option::is_some) {
        return work();
    }
    PLAN.set(Some(Plan::default()));
    let reset = Reset;
    let result = work()?;
    let plan = PLAN.take().unwrap_or_default();
    drop(reset);
    commit(&plan.files)?;
    for line in plan.lines {
        crate::rrgen::say_line(&line);
    }
    Ok(result)
}

/// Prints a progress line once the files it is about are written.
pub fn say(line: String) {
    let now = PLAN.with_borrow_mut(|plan| match plan {
        Some(plan) => {
            plan.lines.push(line);
            None
        }
        None => Some(line),
    });
    if let Some(line) = now {
        crate::rrgen::say_line(&line);
    }
}

pub fn exists(path: &Path) -> bool {
    planned(path).is_some() || path.exists()
}

/// The file's text, with `\n` line endings.
///
/// # Errors
///
/// When the file is not there or is not UTF-8.
pub fn read_to_string(path: &Path) -> io::Result<String> {
    planned(path).map_or_else(|| Ok(fs::read_to_string(path)?.replace("\r\n", "\n")), Ok)
}

/// Writes `content`, making the folders on the way.
///
/// # Errors
///
/// Outside a transaction, when the file cannot be written.
pub fn write(path: &Path, content: impl Into<String>) -> io::Result<()> {
    let content = content.into();
    let key = key(path);
    let now = PLAN.with_borrow_mut(|plan| match plan {
        Some(plan) => {
            plan.files.insert(key, content);
            None
        }
        None => Some(content),
    });
    now.map_or(Ok(()), |content| to_disk(path, &content))
}

/// The names of the files in `dir`, sorted.
pub fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let dir = key(dir);
    PLAN.with_borrow(|plan| {
        names.extend(
            plan.iter()
                .flat_map(|plan| plan.files.keys())
                .filter(|path| path.parent() == Some(&dir))
                .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned())),
        );
    });
    names.sort();
    names.dedup();
    names
}

/// One spelling per file: a generator reaches the same one as `src/app.rs` and
/// as `./src/app.rs`.
fn key(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn planned(path: &Path) -> Option<String> {
    let key = key(path);
    PLAN.with_borrow(|plan| plan.as_ref()?.files.get(&key).cloned())
}

fn to_disk(path: &Path, content: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // The line endings the file has: `read_to_string` took them off.
    let windows = fs::read(path).is_ok_and(|old| old.windows(2).any(|pair| pair == b"\r\n"));
    if windows {
        fs::write(path, content.replace("\r\n", "\n").replace('\n', "\r\n"))
    } else {
        fs::write(path, content)
    }
}

fn commit(files: &BTreeMap<PathBuf, String>) -> Result<(), Error> {
    for (path, content) in files {
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let Err(err) = syn::parse_file(content) else {
            continue;
        };
        // A file that did not parse before is the user's to finish.
        if fs::read_to_string(path).is_ok_and(|old| syn::parse_file(&old).is_err()) {
            continue;
        }
        let at = err.span().start();
        return Err(Error::DoesNotParse {
            path: shown(path),
            line: content
                .lines()
                .nth(at.line.saturating_sub(1))
                .unwrap_or_default()
                .trim()
                .to_string(),
            reason: err.to_string(),
        });
    }

    let mut undo: Vec<(&Path, Option<Vec<u8>>)> = Vec::new();
    for (path, content) in files {
        undo.push((path, fs::read(path).ok()));
        if let Err(err) = to_disk(path, content) {
            for (path, before) in undo {
                let _ =
                    before.map_or_else(|| fs::remove_file(path), |before| fs::write(path, before));
            }
            return Err(err.into());
        }
    }
    Ok(())
}

/// `path` from the current directory, when it is under it.
fn shown(path: &Path) -> String {
    std::env::current_dir()
        .ok()
        .and_then(|dir| path.strip_prefix(dir).ok())
        .unwrap_or(path)
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> tree_fs::Tree {
        tree_fs::TreeBuilder::default()
            .drop(true)
            .add("src/lib.rs", "pub mod a;\n")
            .create()
            .unwrap()
    }

    fn fail() -> Error {
        Error::Message("stop".to_string())
    }

    #[test]
    fn a_failure_leaves_the_disk_alone_and_a_success_writes_everything() {
        let tree = root();
        let (lib, new) = (tree.root.join("src/lib.rs"), tree.root.join("src/a/b.rs"));
        let work = |ok: bool| {
            transaction(|| {
                write(&lib, "pub mod b;\n")?;
                write(&new, "fn b() {}\n")?;
                assert_eq!(read_to_string(&lib)?, "pub mod b;\n");
                assert!(exists(&new));
                assert_eq!(names_in(&tree.root.join("src/a")), ["b.rs"]);
                if ok {
                    Ok(())
                } else {
                    Err(fail())
                }
            })
        };

        work(false).unwrap_err();
        assert_eq!(fs::read_to_string(&lib).unwrap(), "pub mod a;\n");
        assert!(!tree.root.join("src/a").exists());

        work(true).unwrap();
        assert_eq!(fs::read_to_string(&lib).unwrap(), "pub mod b;\n");
        assert_eq!(fs::read_to_string(&new).unwrap(), "fn b() {}\n");
    }

    #[test]
    fn rust_that_no_longer_parses_is_not_written() {
        let tree = root();
        let lib = tree.root.join("src/lib.rs");
        let err = transaction(|| {
            write(&tree.root.join("notes.txt"), "text (")?;
            write(&lib, "fn a( let x = 1;\n")?;
            Ok::<_, Error>(())
        })
        .unwrap_err();
        assert!(err.to_string().contains("fn a( let x = 1;"), "{err}");
        assert_eq!(fs::read_to_string(&lib).unwrap(), "pub mod a;\n");
        assert!(!tree.root.join("notes.txt").exists());
    }

    #[test]
    fn a_write_that_fails_takes_the_others_back() {
        let tree = root();
        // `src/lib.rs` is a file, so nothing can be written below it.
        transaction(|| {
            write(&tree.root.join("a.txt"), "a")?;
            write(&tree.root.join("src/lib.rs/z.txt"), "z")?;
            Ok::<_, Error>(())
        })
        .unwrap_err();
        assert!(!tree.root.join("a.txt").exists());
    }

    #[test]
    fn windows_line_endings_stay() {
        let tree = root();
        let lib = tree.root.join("src/lib.rs");
        fs::write(&lib, "pub mod a;\r\npub mod b;\r\n").unwrap();
        let old = read_to_string(&lib).unwrap();
        assert_eq!(old, "pub mod a;\npub mod b;\n");
        write(&lib, format!("{old}pub mod c;\n")).unwrap();
        assert_eq!(
            fs::read_to_string(&lib).unwrap(),
            "pub mod a;\r\npub mod b;\r\npub mod c;\r\n"
        );
    }

    #[test]
    fn a_panic_does_not_leave_the_plan_open() {
        let tree = root();
        let panicked =
            std::panic::catch_unwind(|| transaction(|| -> Result<(), Error> { panic!("no") }));
        assert!(panicked.is_err());
        write(&tree.root.join("a.txt"), "a").unwrap();
        assert!(tree.root.join("a.txt").exists());
    }
}
