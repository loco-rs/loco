//! Mechanical code changes between versions, for `app update --fix`.

use std::{
    fs,
    path::{Path, PathBuf},
};

use regex::Regex;

use crate::Result;

/// One file a fix rewrites or moves. Paths are relative to the app's root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub path: PathBuf,
    /// Where the file goes, when it moves.
    pub to: Option<PathBuf>,
    pub before: String,
    pub after: String,
}

/// A change the app can take, and the files it touches.
#[derive(Debug, Clone)]
pub struct Fix {
    pub id: &'static str,
    pub description: &'static str,
    pub edits: Vec<Edit>,
    /// Why it cannot be applied as it is.
    pub blocked: Option<String>,
}

/// The fixes that apply to the app at `root`.
///
/// # Errors
///
/// When a source file cannot be read.
pub fn detect(root: &Path) -> Result<Vec<Fix>> {
    Ok(workers_to_jobs(root)?.into_iter().collect())
}

/// Every file under `dir`, relative to `root`, in name order.
fn files(root: &Path, dir: &str) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::from(dir)];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(root.join(&dir)) else {
            continue;
        };
        for entry in entries {
            let entry = entry?;
            let path = dir.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Renames the app's own `workers` module to `jobs` in one source file.
///
/// Only what names that module is touched: `crate::workers` and
/// `<app>::workers`, and `workers` listed directly in a `use crate::{..}` or
/// `use <app>::{..}`. A `workers` of something else (a `workers` controller or
/// model, `config.workers`) stays. `root` is a crate root or `tests/mod.rs`,
/// which also declare the module.
pub(crate) fn rename_workers(source: &str, app: &str, root: bool) -> String {
    let app = regex::escape(app);
    let mut roots = format!("crate|{app}");
    if root {
        roots.push_str("|self");
    }
    // The patterns are built from an escaped name and cannot fail.
    let (Ok(path), Ok(declared), Ok(group), Ok(bare)) = (
        Regex::new(&format!(r"\b({roots})::workers\b")),
        Regex::new(r"(?m)^([ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?mod[ \t]+)workers\b"),
        Regex::new(&format!(r"\buse[ \t]+(?:{roots})::\{{")),
        Regex::new(r"(^|[^:.\w])workers::"),
    ) else {
        return source.to_string();
    };
    let mut out = path.replace_all(source, "${1}::jobs").into_owned();
    if root {
        out = declared.replace_all(&out, "${1}jobs").into_owned();
    }

    // Inside `use crate::{ .. }`, the items at the first level.
    let starts: Vec<usize> = group.find_iter(&out).map(|m| m.end()).collect();
    let mut items = Vec::new();
    // Whether the module's own name is imported, so `workers::x` uses it.
    let mut imported = Regex::new(&format!(r"\buse[ \t]+(?:{roots})::jobs[ \t]*;"))
        .is_ok_and(|re| re.is_match(&out));
    for start in starts {
        let mut depth = 1;
        let mut at_item = true;
        // Where a comment being skipped ends.
        let mut skip_to = 0;
        for (offset, c) in out[start..].char_indices() {
            if offset < skip_to {
                continue;
            }
            let comment = &out[start + offset..];
            if comment.starts_with("//") {
                skip_to = offset + comment.find('\n').unwrap_or(comment.len());
                continue;
            }
            if let Some(body) = comment.strip_prefix("/*") {
                skip_to = offset + body.find("*/").map_or(comment.len(), |end| end + 4);
                continue;
            }
            if at_item && !c.is_whitespace() {
                let rest = &out[start + offset..];
                if let Some(after) = rest.strip_prefix("workers")
                    && !after.starts_with(|c: char| c.is_alphanumeric() || c == '_')
                    && depth == 1
                {
                    items.push(start + offset);
                    imported |= !after.trim_start().starts_with("::");
                }
                at_item = false;
            }
            match c {
                '{' => {
                    depth += 1;
                    at_item = true;
                }
                '}' => depth -= 1,
                ',' => at_item = true,
                _ => {}
            }
            if depth == 0 {
                break;
            }
        }
    }
    // An unclosed group (in a comment, say) scans past the next one.
    items.sort_unstable();
    items.dedup();
    for at in items.into_iter().rev() {
        out.replace_range(at..at + "workers".len(), "jobs");
    }
    if imported || root {
        out = bare.replace_all(&out, "${1}jobs::").into_owned();
    }
    out
}

/// The name the app's code is imported by.
fn crate_name(root: &Path) -> String {
    let manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    let manifest: toml::Table = manifest.parse().unwrap_or_default();
    let named = |table: &str| {
        manifest
            .get(table)
            .and_then(|t| t.get("name"))
            .and_then(toml::Value::as_str)
            .map(|name| name.replace('-', "_"))
    };
    named("lib")
        .or_else(|| named("package"))
        .unwrap_or_else(|| "crate".to_string())
}

/// Where a path under `workers` goes. An insta snapshot also has the module in
/// its name.
fn moved(path: &Path) -> Option<PathBuf> {
    for base in ["src", "tests"] {
        if path == Path::new(base).join("workers.rs") {
            return Some(Path::new(base).join("jobs.rs"));
        }
        if let Ok(rest) = path.strip_prefix(Path::new(base).join("workers")) {
            let mut to = Path::new(base).join("jobs").join(rest);
            if to.extension().is_some_and(|e| e == "snap")
                && let Some(name) = to.file_name().and_then(|n| n.to_str())
            {
                let name = name.replace("__workers__", "__jobs__");
                to.set_file_name(name);
            }
            return Some(to);
        }
    }
    None
}

fn workers_to_jobs(root: &Path) -> Result<Option<Fix>> {
    if !root.join("src/workers").is_dir() {
        return Ok(None);
    }
    let blocked = ["src/jobs", "src/jobs.rs", "tests/jobs", "tests/jobs.rs"]
        .iter()
        .find(|path| root.join(path).exists())
        .map(|path| format!("`{path}` already exists: merge the two by hand"));

    let app = crate_name(root);
    let mut edits = Vec::new();
    for dir in ["src", "tests", "examples"] {
        for path in files(root, dir)? {
            let to = moved(&path);
            let rust = path.extension().is_some_and(|e| e == "rs");
            if !rust && to.is_none() {
                continue;
            }
            let crate_root = ["src/lib.rs", "src/main.rs", "tests/mod.rs"]
                .iter()
                .any(|root| path == Path::new(root));
            let before = String::from_utf8_lossy(&fs::read(root.join(&path))?).into_owned();
            let after = if rust {
                rename_workers(&before, &app, crate_root)
            } else {
                before.clone()
            };
            if to.is_some() || before != after {
                edits.push(Edit {
                    path,
                    to,
                    before,
                    after,
                });
            }
        }
    }
    Ok(Some(Fix {
        id: "workers-to-jobs",
        description: "Rename `src/workers/` to `src/jobs/`",
        edits,
        blocked,
    }))
}

/// Writes a fix's edits.
///
/// # Errors
///
/// When the fix is blocked or a file cannot be written.
pub fn apply(root: &Path, fix: &Fix) -> Result<()> {
    if let Some(why) = &fix.blocked {
        return Err(crate::Error::Message(why.clone()));
    }
    for edit in &fix.edits {
        let from = root.join(&edit.path);
        match &edit.to {
            Some(to) => {
                let to = root.join(to);
                if let Some(parent) = to.parent() {
                    fs::create_dir_all(parent)?;
                }
                // Moved as bytes, so a file that is not text survives.
                fs::rename(&from, &to)?;
                if edit.before != edit.after {
                    fs::write(&to, &edit.after)?;
                }
            }
            None => fs::write(&from, &edit.after)?,
        }
    }
    // Directories the moves emptied, deepest first.
    for dir in ["src/workers", "tests/workers"] {
        remove_empty(&root.join(dir));
    }
    Ok(())
}

fn remove_empty(dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                remove_empty(&entry.path());
            }
        }
        // Fails, and leaves it, when something is still inside.
        fs::remove_dir(dir).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_the_apps_workers_module_only() {
        let source = "use crate::{controllers::workers, models, workers::downloader::Worker};\nuse demo::workers::a::Worker;\nfn f(c: &Config) { c.workers.mode; crate::workers::x(); models::workers::y(); }\npub mod workers;\n";
        assert_eq!(
            rename_workers(source, "demo", false),
            "use crate::{controllers::workers, models, jobs::downloader::Worker};\nuse demo::jobs::a::Worker;\nfn f(c: &Config) { c.workers.mode; crate::jobs::x(); models::workers::y(); }\npub mod workers;\n"
        );
        assert_eq!(
            rename_workers(
                "use crate::{models, // note\n /* b */ workers::a::W};\n",
                "demo",
                false
            ),
            "use crate::{models, // note\n /* b */ jobs::a::W};\n"
        );
        assert_eq!(
            rename_workers("// use crate::{\nuse crate::{workers::a};\n", "demo", false),
            "// use crate::{\nuse crate::{jobs::a};\n"
        );
        assert_eq!(
            rename_workers("pub mod workers;\n", "demo", true),
            "pub mod jobs;\n"
        );
        assert_eq!(
            rename_workers(
                "use crate::{models, workers};\nfn f() { workers::a(); }\n",
                "demo",
                false
            ),
            "use crate::{models, jobs};\nfn f() { jobs::a(); }\n"
        );
    }

    #[test]
    fn moves_the_directories_and_rewrites_the_app() {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("src/lib.rs", "pub mod workers;\n")
            .add("src/workers/mod.rs", "pub mod a;\n")
            .add("src/workers/a.rs", "pub struct Worker;\n")
            .add("tests/workers/a.rs", "use demo::workers::a::Worker;\n")
            .add("tests/workers/snapshots/mod__workers__a.snap", "x\n")
            .add("src/controllers/mod.rs", "pub mod workers;\n")
            .add("Cargo.toml", "[package]\nname = \"demo\"\n")
            .create()
            .unwrap();
        let fixes = detect(&tree.root).unwrap();
        assert_eq!(fixes.len(), 1);
        apply(&tree.root, &fixes[0]).unwrap();
        let read = |p: &str| fs::read_to_string(tree.root.join(p)).unwrap();
        assert_eq!(read("src/lib.rs"), "pub mod jobs;\n");
        assert_eq!(read("src/jobs/a.rs"), "pub struct Worker;\n");
        assert_eq!(read("tests/jobs/a.rs"), "use demo::jobs::a::Worker;\n");
        assert_eq!(read("tests/jobs/snapshots/mod__jobs__a.snap"), "x\n");
        // A controller called `workers` is not the module being renamed.
        assert_eq!(read("src/controllers/mod.rs"), "pub mod workers;\n");
        assert!(!tree.root.join("src/workers").exists());
        assert!(detect(&tree.root).unwrap().is_empty());
    }
}
