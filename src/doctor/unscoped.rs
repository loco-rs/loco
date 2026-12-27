//! `cargo loco doctor`: ORM statements on a path that has no database scope.
//!
//! There is no process-wide default database. Loco scopes everything it runs
//! for the app (requests, jobs, tasks, `db` commands, boot hooks), so the
//! paths left are the ones the app starts itself:
//!
//! - a `std::thread::spawn` closure that reaches the ORM (a thread starts
//!   with no scope, as a bare `tokio::spawn` does);
//! - a `#[tokio::main]` or `#[tokio::test]` function that runs a model
//!   statement with neither a scope around it nor `.on(..)` on it.
//!
//! This is a source scan, like the spawn check: it sees a statement written
//! in the function, not one reached through a helper it calls. A function
//! that opens a scope anywhere in it (`.scope(`, `scope_with(`, `request(`,
//! `scoped(`, `transaction(`) is not flagged.

use std::{fs, path::Path, sync::OnceLock};

use regex::Regex;

use super::{
    spawn::{argument, mask, model_names, re, reaches_orm, rs_files},
    Check, CheckStatus,
};

/// One unscoped path, relative to the app directory.
#[derive(Debug, PartialEq, Eq)]
struct Finding {
    file: String,
    line: usize,
    what: &'static str,
}

/// `std::thread::spawn(` and `thread::spawn(`.
fn thread_spawn() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    re(
        &CELL,
        r"(?:\bstd\s*::\s*)?\bthread\s*::\s*(?:Builder\b[^;]*?\.\s*)?spawn\s*\(",
    )
}

/// A `#[tokio::main]` / `#[tokio::test]` attribute (with arguments or not).
fn entry_attr() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    re(&CELL, r"#\[\s*tokio\s*::\s*(main|test)\b[^\]]*\]")
}

/// Something in a function body that puts a database in scope.
fn opens_scope() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    re(
        &CELL,
        r"\.\s*(?:scope|scope_with|sync_scope|db_scope)\s*\(|\b(?:request|scoped|transaction)\s*(?:::\s*<[^>]*>\s*)?\(",
    )
}

/// The associated functions that start a statement on a model.
const STATEMENT_STARTS: &[&str] = &[
    "all",
    "average",
    "count",
    "create",
    "delete_all",
    "exists",
    "filter",
    "find",
    "find_by",
    "find_many",
    "first",
    "ids",
    "insert_all",
    "last",
    "maximum",
    "minimum",
    "new",
    "order",
    "pluck",
    "query",
    "sum",
    "update_all",
    "upsert_all",
];

/// Whether code names its database (`.on(..)`) or scopes itself.
fn names_its_database(code: &str) -> bool {
    code.contains(".on(") || code.contains(".on (") || opens_scope().is_match(code)
}

fn line_of(masked: &str, at: usize) -> usize {
    masked[..at].bytes().filter(|&c| c == b'\n').count() + 1
}

/// The model statements in `body` (masked) that name no database: those
/// awaited without `.on(..)` in the same expression. Offsets into `body`.
fn bare_statements(body: &str, models: &[String]) -> Vec<usize> {
    let mut found = Vec::new();
    for model in models {
        for (at, _) in body.match_indices(model.as_str()) {
            if body[..at]
                .bytes()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                continue;
            }
            let rest = &body[at + model.len()..];
            let Some(rest) = rest.trim_start().strip_prefix("::") else {
                continue;
            };
            let rest = rest.trim_start();
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !STATEMENT_STARTS.contains(&name.as_str()) {
                continue;
            }
            // The expression runs to the end of the statement.
            let end = rest.find(';').unwrap_or(rest.len());
            let expr = &rest[..end];
            if expr.contains(".await") && !expr.contains(".on(") && !expr.contains(".on (") {
                found.push(at);
            }
        }
    }
    found.sort_unstable();
    found
}

/// The unscoped paths in one file (masked line numbers).
fn findings_in(text: &str, models: &[String], scan_entries: bool) -> Vec<(usize, &'static str)> {
    let masked = mask(text);
    let mut found = Vec::new();
    for m in thread_spawn().find_iter(&masked) {
        let open = m.end() - 1;
        let closure = argument(&masked, open);
        // A thread that names its database on each statement needs no scope.
        if reaches_orm(closure, models) && !names_its_database(closure) {
            found.push((line_of(&masked, m.start()), "std::thread::spawn"));
        }
    }
    if scan_entries {
        for caps in entry_attr().captures_iter(&masked) {
            let Some(attr) = caps.get(0) else { continue };
            let what = if &caps[1] == "main" {
                "#[tokio::main]"
            } else {
                "#[tokio::test]"
            };
            let after = attr.end();
            let Some(open) = masked[after..].find('{').map(|p| after + p) else {
                continue;
            };
            let body = argument(&masked, open);
            if opens_scope().is_match(body) {
                continue;
            }
            if let Some(&first) = bare_statements(body, models).first() {
                found.push((line_of(&masked, open + 1 + first), what));
            }
        }
    }
    found.sort_unstable();
    found
}

fn findings(root: &Path) -> Vec<Finding> {
    let src = root.join("src");
    let models = model_names(&src);
    let mut files = Vec::new();
    for dir in ["src", "tests", "examples"] {
        rs_files(&root.join(dir), &mut files);
    }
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
        for (line, what) in findings_in(&text, &models, true) {
            found.push(Finding {
                file: file.clone(),
                line,
                what,
            });
        }
    }
    found
}

/// The doctor check: a warning listing each path whose ORM statements have
/// no database in scope.
///
/// `root` is the app directory (the one holding `src/`).
pub fn check(root: &Path) -> Check {
    let found = findings(root);
    if found.is_empty() {
        return Check {
            status: CheckStatus::Ok,
            message: "database scope: every ORM path found has one".to_string(),
            description: None,
        };
    }
    let places: Vec<String> = found
        .iter()
        .map(|f| format!("{}:{} ({})", f.file, f.line, f.what))
        .collect();
    Check {
        status: CheckStatus::NotConfigure,
        message: format!(
            "database scope: {} path{} without one",
            found.len(),
            if found.len() == 1 { "" } else { "s" },
        ),
        description: Some(format!(
            "{}\n   There is no process-wide default database: a statement outside every scope \
             fails with \"no database in scope\". Wrap the code in `ctx.db.scope(async {{ .. }})` \
             (in a test, `crate::support::scoped` or `request(..)`), or name the database on the \
             statement with `.on(&db)`.",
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
    fn flags_a_thread_that_reaches_the_orm() {
        let src = "fn a(db: Db) {\n    std::thread::spawn(move || block_on(Post::count()));\n    thread::spawn(|| log());\n    std::thread::spawn(move || block_on(raw::execute(s).run().on(&admin)));\n}\n";
        assert_eq!(
            findings_in(src, &models(), false),
            vec![(2, "std::thread::spawn")]
        );
    }

    #[test]
    fn flags_an_unscoped_test_statement() {
        let src = "#[tokio::test]\nasync fn t() {\n    let _boot = boot_test().await;\n    let n = Post::count()\n        .await;\n}\n";
        assert_eq!(
            findings_in(src, &models(), true),
            vec![(4, "#[tokio::test]")]
        );
    }

    #[test]
    fn flags_an_unscoped_main() {
        let src = "#[tokio::main]\nasync fn main() {\n    let db = Db::connect(URL).await.unwrap();\n    Post::new().set(Post::title, \"x\").create().await.unwrap();\n}\n";
        assert_eq!(
            findings_in(src, &models(), true),
            vec![(4, "#[tokio::main]")]
        );
    }

    #[test]
    fn leaves_scoped_and_named_statements() {
        let scoped = "#[tokio::test]\nasync fn t() {\n    db.scope(async { Post::count().await }).await;\n}\n";
        let named = "#[tokio::test]\nasync fn t() {\n    Post::count().on(&db).await;\n}\n";
        let request = "#[tokio::test]\nasync fn t() {\n    request::<App, _, _>(|r, ctx| async move { Post::count().await }).await;\n}\n";
        let helper = "#[tokio::test]\nasync fn t() {\n    User::find_by_email(e, &db).await;\n    Postman::count().await;\n}\n";
        for src in [scoped, named, request, helper] {
            assert!(findings_in(src, &models(), true).is_empty(), "{src}");
        }
    }

    #[test]
    fn reports_each_place_with_the_fix() {
        let tree = tree_fs::TreeBuilder::default()
            .add(
                "src/models/posts.rs",
                "#[model(crate = loco_rs::orm)]\npub struct Post {\n    pub id: i64,\n}\n",
            )
            .add(
                "tests/models/posts.rs",
                "#[tokio::test]\nasync fn t() {\n    Post::count().await.unwrap();\n}\n",
            )
            .create()
            .expect("tree");
        let check = check(&tree.root);
        assert_eq!(check.status, CheckStatus::NotConfigure);
        assert_eq!(check.message, "database scope: 1 path without one");
        let description = check.description.expect("description");
        assert!(description.starts_with("tests/models/posts.rs:3 (#[tokio::test])\n"));
        assert!(description.contains(".on(&db)"));
    }

    #[test]
    fn an_app_without_such_paths_is_ok() {
        let tree = tree_fs::TreeBuilder::default()
            .add("src/lib.rs", "pub mod app;\n")
            .create()
            .expect("tree");
        assert_eq!(check(&tree.root).status, CheckStatus::Ok);
    }
}
