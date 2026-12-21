//! `cargo loco doctor`: a bare `tokio::spawn` whose future reaches the ORM.
//!
//! A spawned task does not inherit the request's (or job's, or task's)
//! database scope, so loco-orm statements in it fail with "no database in
//! scope", and run outside any open transaction. `loco_rs::spawn` carries the
//! scope into the task.
//!
//! This is a source scan, not a type check. A spawn is flagged when the
//! future it is handed names the ORM: `ctx`, `db`, `Current`, `transaction`,
//! `orm`, `models::`, or a `#[model]` type of the app. A future that reaches
//! the ORM only through a helper function it calls is not found; one that
//! re-enters a scope itself (`db.scope(..)`) is not flagged.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use regex::Regex;

use super::{Check, CheckStatus};

/// One bare spawn whose future reaches the ORM.
#[derive(Debug, PartialEq, Eq)]
struct Finding {
    /// Relative to the app directory.
    file: String,
    line: usize,
}

pub(super) fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

/// `tokio::spawn(` and `tokio::task::spawn(`, always.
fn qualified_spawn() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    re(&CELL, r"\btokio\s*::\s*(?:task\s*::\s*)?spawn\s*\(")
}

/// `spawn(` and `task::spawn(` not preceded by a path or a method call: the
/// tokio one when the file imports it.
fn unqualified_spawn() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    re(&CELL, r"(?:^|[^\w:.])((?:task\s*::\s*)?spawn)\s*\(")
}

/// `use tokio::spawn`, `use tokio::task::spawn`, or `spawn` inside a tokio
/// use-group.
fn imports_spawn() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    re(&CELL, r"\buse\s+tokio\s*::[^;]*\bspawn\b[^;]*;")
}

/// `use tokio::task;` (or `task` in a tokio use-group), for `task::spawn(`.
fn imports_task() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    re(
        &CELL,
        r"\buse\s+tokio\s*::\s*(?:\{[^;]*\btask\b[^;]*\}|task)\s*;",
    )
}

/// What the ORM looks like in a spawned future.
fn orm_signal() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    re(
        &CELL,
        r"\b(?:ctx|db|Current|transaction|orm|loco_orm)\b|\bmodels\s*::",
    )
}

/// A spawned future that opens its own scope.
fn scopes_itself() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    re(&CELL, r"\.\s*scope\s*\(")
}

/// The name of a `#[model]` struct, with other attributes allowed between.
fn model_struct() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    re(
        &CELL,
        r"#\[\s*model\b[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*pub(?:\([^)]*\))?\s+struct\s+(\w+)",
    )
}

/// `text` with comments and the contents of string and char literals blanked
/// to spaces. Newlines are kept, so byte offsets and line numbers still hold.
pub(super) fn mask(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = b.to_vec();
    let blank = |out: &mut Vec<u8>, from: usize, to: usize| {
        for c in &mut out[from..to] {
            if *c != b'\n' {
                *c = b' ';
            }
        }
    };
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let end = b[i..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .map_or(b.len(), |p| i + p);
                blank(&mut out, i, end);
                i = end;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let mut depth = 0usize;
                let start = i;
                while i < b.len() {
                    if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
                        depth += 1;
                        i += 2;
                    } else if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
                blank(&mut out, start, i.min(b.len()));
            }
            b'r' if (i == 0 || !is_ident(b[i - 1]))
                && matches!(b.get(i + 1), Some(b'"' | b'#')) =>
            {
                let hashes = b[i + 1..].iter().take_while(|&&c| c == b'#').count();
                if b.get(i + 1 + hashes) != Some(&b'"') {
                    i += 1;
                    continue;
                }
                let body = i + 2 + hashes;
                let close: Vec<u8> = std::iter::once(b'"')
                    .chain(std::iter::repeat_n(b'#', hashes))
                    .collect();
                let end = b[body..]
                    .windows(close.len())
                    .position(|w| w == close.as_slice())
                    .map_or(b.len(), |p| body + p);
                blank(&mut out, body, end);
                i = (end + close.len()).min(b.len());
            }
            b'"' => {
                let start = i + 1;
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                blank(&mut out, start, i.min(b.len()));
                i += 1;
            }
            // A char literal ('x', '\n', '\u{..}'); a lifetime has no closing quote.
            b'\'' => {
                let end = if b.get(i + 1) == Some(&b'\\') {
                    b[i + 2..]
                        .iter()
                        .position(|&c| c == b'\'')
                        .map(|p| i + 2 + p)
                } else {
                    let ch_len = text[i + 1..].chars().next().map_or(1, char::len_utf8);
                    (b.get(i + 1 + ch_len) == Some(&b'\'')).then_some(i + 1 + ch_len)
                };
                if let Some(end) = end {
                    blank(&mut out, i + 1, end);
                    i = end + 1;
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// The text between the `(` at `open` and its matching `)`.
pub(super) fn argument(masked: &str, open: usize) -> &str {
    let mut depth = 0usize;
    for (i, c) in masked[open..].char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return &masked[open + 1..open + i];
                }
            }
            _ => {}
        }
    }
    &masked[open + 1..]
}

/// Whether a spawned future (its masked source) reaches the ORM.
pub(super) fn reaches_orm(future: &str, models: &[String]) -> bool {
    if scopes_itself().is_match(future) {
        return false;
    }
    orm_signal().is_match(future)
        || models.iter().any(|model| {
            future.match_indices(model.as_str()).any(|(at, _)| {
                let before = future[..at].bytes().next_back();
                let after = future[at + model.len()..].trim_start();
                !before.is_some_and(is_ident) && after.starts_with("::")
            })
        })
}

/// The bare spawns in one file whose future reaches the ORM, as line numbers.
fn spawns_in(text: &str, models: &[String], in_models_dir: bool) -> Vec<usize> {
    let masked = mask(text);
    let mut opens: Vec<usize> = qualified_spawn()
        .find_iter(&masked)
        .map(|m| m.end() - 1)
        .collect();
    let has_spawn = imports_spawn().is_match(&masked);
    let has_task = imports_task().is_match(&masked);
    for caps in unqualified_spawn().captures_iter(&masked) {
        let Some(name) = caps.get(1) else { continue };
        let qualified = name.as_str().starts_with("task");
        if (qualified && has_task) || (!qualified && has_spawn) {
            let open = masked[name.end()..].find('(').map(|p| name.end() + p);
            opens.extend(open);
        }
    }
    opens.sort_unstable();
    opens.dedup();
    opens
        .into_iter()
        .filter(|&open| in_models_dir || reaches_orm(argument(&masked, open), models))
        .map(|open| masked[..open].bytes().filter(|&c| c == b'\n').count() + 1)
        .collect()
}

pub(super) fn rs_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rs_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// The `#[model]` struct names declared under `src/models`.
pub(super) fn model_names(src: &Path) -> Vec<String> {
    let mut files = Vec::new();
    rs_files(&src.join("models"), &mut files);
    let mut names: Vec<String> = files
        .iter()
        .filter_map(|f| fs::read_to_string(f).ok())
        .flat_map(|text| {
            model_struct()
                .captures_iter(&mask(&text))
                .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
                .collect::<Vec<_>>()
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

fn findings(root: &Path) -> Vec<Finding> {
    let src = root.join("src");
    let models = model_names(&src);
    let models_dir = src.join("models");
    let mut files = Vec::new();
    rs_files(&src, &mut files);
    let mut found = Vec::new();
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let file = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        for line in spawns_in(&text, &models, path.starts_with(&models_dir)) {
            found.push(Finding {
                file: file.clone(),
                line,
            });
        }
    }
    found
}

/// The doctor check: a warning listing each bare spawn that reaches the ORM.
///
/// `root` is the app directory (the one holding `src/`).
pub fn check(root: &Path) -> Check {
    let found = findings(root);
    if found.is_empty() {
        return Check {
            status: CheckStatus::Ok,
            message: "tokio::spawn: no bare spawn reaches the ORM".to_string(),
            description: None,
        };
    }
    let places: Vec<String> = found
        .iter()
        .map(|f| format!("{}:{}", f.file, f.line))
        .collect();
    Check {
        status: CheckStatus::NotConfigure,
        message: format!(
            "tokio::spawn: {} bare spawn{} reach{} the ORM",
            found.len(),
            if found.len() == 1 { "" } else { "s" },
            if found.len() == 1 { "es" } else { "" },
        ),
        description: Some(format!(
            "{}\n   A spawned task loses the database scope of the request, job or task that \
             spawned it, so its statements fail with \"no database in scope\" and run outside \
             any open transaction. Use `loco_rs::spawn(..)`, which carries the scope into the task.",
            places.join("\n   ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn models() -> Vec<String> {
        vec!["Post".to_string()]
    }

    #[test]
    fn flags_a_spawn_that_reaches_the_orm() {
        let src = "fn a(ctx: AppContext) {\n    tokio::spawn(async move { Post::find(1, &ctx.db).await });\n}\n";
        assert_eq!(spawns_in(src, &models(), false), vec![2]);
    }

    #[test]
    fn flags_each_spelling_of_the_tokio_spawn() {
        let src = "use tokio::spawn;\nuse tokio::task;\nfn a() {\n    spawn(async { Post::count().await });\n    task::spawn(async { Current::get() });\n    tokio::task::spawn(async { transaction(|cur| async {}).await });\n}\n";
        assert_eq!(spawns_in(src, &models(), false), vec![4, 5, 6]);
    }

    #[test]
    fn leaves_spawns_that_do_not_reach_the_orm() {
        let src = "fn a() {\n    tokio::spawn(async { send_metrics().await });\n    tokio::spawn(async { Postman::ring() });\n    tokio::task::spawn_blocking(|| ctx.db);\n}\n";
        assert!(spawns_in(src, &models(), false).is_empty());
    }

    #[test]
    fn leaves_a_spawn_that_scopes_itself() {
        let src = "fn a(db: Db) {\n    tokio::spawn(db.clone().scope(async move { Post::count().await }));\n}\n";
        assert!(spawns_in(src, &models(), false).is_empty());
    }

    #[test]
    fn leaves_other_spawns_and_unimported_names() {
        // No tokio import: `spawn` is someone else's; a method and another
        // crate's path are not tokio's either; `loco_rs::spawn` is the fix.
        let src = "fn a() {\n    spawn(async { ctx.db });\n    runtime.spawn(async { ctx.db });\n    loco_rs::spawn(async { ctx.db });\n    smol::spawn(async { ctx.db });\n}\n";
        assert!(spawns_in(src, &models(), false).is_empty());
    }

    #[test]
    fn ignores_comments_and_strings() {
        let src = "fn a() {\n    // tokio::spawn(async { ctx.db });\n    /* tokio::spawn(async { ctx.db }); */\n    let s = \"tokio::spawn(async { ctx.db })\";\n    let r = r#\"tokio::spawn(ctx)\"#;\n    tokio::spawn(async { log(\"db\") });\n}\n";
        assert!(spawns_in(src, &models(), false).is_empty());
    }

    #[test]
    fn every_spawn_in_a_model_file_reaches_the_orm() {
        let src = "fn a() {\n    tokio::spawn(async { recalc().await });\n}\n";
        assert_eq!(spawns_in(src, &models(), true), vec![2]);
    }

    #[test]
    fn reads_model_names_and_reports_each_place() {
        let tree = tree_fs::TreeBuilder::default()
            .add(
                "src/models/posts.rs",
                "#[model(crate = loco_rs::orm)]\n#[derive(Debug)]\npub struct Post {\n    pub id: i64,\n}\n",
            )
            .add(
                "src/controllers/posts.rs",
                "async fn a() {\n    tokio::spawn(async { Post::count().await });\n}\n",
            )
            .add(
                "src/workers/report.rs",
                "async fn b() {\n    tokio::spawn(async { mail().await });\n}\n",
            )
            .create()
            .expect("tree");

        let check = check(&tree.root);
        assert_eq!(check.status, CheckStatus::NotConfigure);
        assert_eq!(check.message, "tokio::spawn: 1 bare spawn reaches the ORM");
        let description = check.description.expect("description");
        assert!(description.starts_with("src/controllers/posts.rs:2\n"));
        assert!(description.contains("loco_rs::spawn"));
    }

    #[test]
    fn an_app_without_such_spawns_is_ok() {
        let tree = tree_fs::TreeBuilder::default()
            .add("src/lib.rs", "pub mod app;\n")
            .create()
            .expect("tree");
        assert_eq!(check(&tree.root).status, CheckStatus::Ok);
    }
}
