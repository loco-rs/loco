//! Compiles every ` ```rust ` block of `skills/loco/` inside a fresh app.
//!
//! An agent copies these snippets into an app that `loco new` made, so that is
//! where they have to build. The app comes from this checkout's `loco new`;
//! `xtask/skill-app/` adds the models and controllers the pages talk about,
//! and `xtask/skill-app/contexts.txt` says what surrounds a snippet that is a
//! few lines of a handler or one method of a trait.
//!
//! The compiler stops at the first stage that has errors, so the snippets it
//! rejects are taken out and the rest compiled again until nothing fails: the
//! report names every bad snippet, not only the first ones found.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use eyre::{bail, eyre};
use regex::Regex;
use serde_json::Value;

const NAME: &str = "myapp";
/// The features beyond a new app's that a recipe tells the reader to turn on.
const FEATURES: &[&str] = &["oauth"];
/// The dependencies a recipe tells the reader to add.
const DEPENDENCIES: &[&str] = &["thiserror = \"2\""];

/// The start of an `impl Hooks`, for `{{hooks}}`; the snippet closes it.
const HOOKS: &str = "struct SkillApp;\nimpl loco_rs::app::Hooks for SkillApp {\n\
     fn app_name() -> &'static str { \"skill\" }\n\
     fn routes(_: &mut RouteSet) {}\n\
     fn migrations() -> loco_rs::orm::migrate::Migrations { crate::migrations::all() }";

/// One ` ```rust ` block.
struct Snippet {
    /// Relative to `skills/loco/`.
    file: String,
    line: usize,
    code: String,
}

/// What surrounds the snippet of `file` that contains `needle`.
struct Context {
    file: String,
    needle: String,
    test: bool,
    text: String,
}

/// Compile every snippet under `project_dir`.
///
/// # Errors
///
/// Returns every snippet the compiler rejects, with its first reason.
pub fn check(project_dir: &Path) -> eyre::Result<()> {
    let snippets = snippets(&project_dir.join(super::SKILL_DIR))?;
    let contexts = contexts(&fs::read_to_string(
        project_dir.join("xtask/skill-app/contexts.txt"),
    )?)?;
    let modules = modules(&snippets, &contexts)?;
    let app = fresh_app(project_dir)?;
    // Files go in with the features and tables the pages have introduced.
    overlay(&project_dir.join("xtask/skill-app"), &app)?;

    let mut failures = BTreeMap::new();
    loop {
        write_modules(&app, &modules, &failures)?;
        let found = compile(project_dir, &app)?;
        if found.is_empty() {
            break;
        }
        failures.extend(found);
    }
    println!(
        "snippet check: {} of {} snippets failed",
        failures.len(),
        snippets.len()
    );
    if failures.is_empty() {
        return Ok(());
    }
    let list: Vec<_> = failures
        .iter()
        .map(|(name, error)| {
            let (file, line) = modules
                .iter()
                .position(|m| &m.name == name)
                .map_or(("", 0), |i| (snippets[i].file.as_str(), snippets[i].line));
            format!("skills/loco/{file}:{line}: {error}")
        })
        .collect();
    bail!(
        "snippets that do not compile in a new app:\n{}",
        list.join("\n")
    )
}

/// Every ` ```rust ` block under `root`, in order.
fn snippets(root: &Path) -> eyre::Result<Vec<Snippet>> {
    let mut files = Vec::new();
    for dir in [root.to_path_buf(), root.join("recipes")] {
        for entry in fs::read_dir(dir)? {
            files.push(entry?.path());
        }
    }
    files.retain(|f| f.extension().is_some_and(|e| e == "md"));
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let file = path.strip_prefix(root)?.to_string_lossy().into_owned();
        // Signatures, not code to copy; the import check covers them.
        if file.ends_with("-index.md") {
            continue;
        }
        out.extend(blocks(&file, &fs::read_to_string(&path)?));
    }
    if out.is_empty() {
        bail!("found no snippets under {}", root.display());
    }
    Ok(out)
}

fn blocks(file: &str, text: &str) -> Vec<Snippet> {
    let mut out = Vec::new();
    let mut open: Option<Snippet> = None;
    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        match &mut open {
            None if trimmed.starts_with("```rust") => {
                open = Some(Snippet {
                    file: file.into(),
                    line: i + 1,
                    code: String::new(),
                });
            }
            Some(_) if trimmed.starts_with("```") => out.extend(open.take()),
            Some(snippet) => {
                let _ = writeln!(snippet.code, "{line}");
            }
            None => {}
        }
    }
    out
}

fn contexts(text: &str) -> eyre::Result<Vec<Context>> {
    let mut out: Vec<Context> = Vec::new();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("=== ") {
            let (head, test) = head
                .strip_suffix(" [test]")
                .map_or((head, false), |h| (h, true));
            let (file, needle) = head
                .split_once(": ")
                .ok_or_else(|| eyre!("`=== <file>: <text>`, not `{line}`"))?;
            out.push(Context {
                file: file.into(),
                needle: needle.into(),
                test,
                text: String::new(),
            });
        } else if let Some(context) = out.last_mut() {
            let _ = writeln!(context.text, "{line}");
        }
    }
    Ok(out)
}

/// A snippet in its context, as a file of the app.
struct Module {
    name: String,
    test: bool,
    source: String,
}

fn modules(snippets: &[Snippet], contexts: &[Context]) -> eyre::Result<Vec<Module>> {
    let mut used = BTreeSet::new();
    let mut out = Vec::new();
    for snippet in snippets {
        let mut found = contexts
            .iter()
            .enumerate()
            .filter(|(_, c)| c.file == snippet.file && snippet.code.contains(&c.needle));
        let context = found.next();
        if let Some((_, second)) = found.next() {
            bail!(
                "{}:{}: two contexts match; `{}` is in more than one snippet",
                snippet.file,
                snippet.line,
                second.needle
            );
        }
        used.extend(context.map(|(i, _)| i));
        let context = context.map(|(_, c)| c);
        let stem = snippet
            .file
            .trim_end_matches(".md")
            .replace(['/', '-'], "_");
        out.push(Module {
            name: format!("{stem}_{}", snippet.line),
            test: context.is_some_and(|c| c.test),
            source: source(
                &snippet.code,
                context.map_or("{{snippet}}", |c| c.text.as_str()),
            ),
        });
    }
    if let Some((_, unused)) = contexts.iter().enumerate().find(|(i, _)| !used.contains(i)) {
        bail!(
            "contexts.txt: no snippet in {} contains `{}`",
            unused.file,
            unused.needle
        );
    }
    Ok(out)
}

fn source(code: &str, context: &str) -> String {
    // Inner attributes only parse at the top of a file.
    let (attributes, code): (Vec<_>, Vec<_>) =
        code.lines().partition(|line| line.starts_with("#!["));
    let mut body = context
        .replace("{{hooks}}", HOOKS)
        .replace("{{snippet}}", &code.join("\n"));
    if !body.contains("use loco_rs::prelude::*;") {
        body.insert_str(0, "use loco_rs::prelude::*;\n");
    }
    format!(
        "#![allow(warnings, clippy::all)]\n{}\n{body}",
        attributes.join("\n")
    )
}

/// A new server-rendered app with a database, the starter most recipes name.
fn fresh_app(project_dir: &Path) -> eyre::Result<PathBuf> {
    let project_dir = project_dir.canonicalize()?;
    let work = project_dir.join("target/agent-skill/snippet-check");
    let app = work.join(NAME);
    if app.exists() {
        fs::remove_dir_all(&app)?;
    }
    fs::create_dir_all(&work)?;
    duct::cmd!(
        "cargo",
        "run",
        "--quiet",
        "--manifest-path",
        project_dir.join("loco-new/Cargo.toml"),
        "--",
        "new",
        "--path",
        &work,
        "--name",
        NAME,
        "--db",
        "sqlite",
        "--bg",
        "async",
        "--assets",
        "serverside",
        "--allow-in-git-repo"
    )
    .env("LOCO_DEV_MODE_PATH", &project_dir)
    .stdout_null()
    .run()?;

    let manifest = app.join("Cargo.toml");
    let mut text = fs::read_to_string(&manifest)?;
    let features: String = FEATURES.iter().map(|f| format!("\"{f}\", ")).collect();
    text = text.replacen(
        "features = [\"sqlite\"",
        &format!("features = [{features}\"sqlite\""),
        1,
    );
    let dependencies = format!("[dependencies]\n{}\n", DEPENDENCIES.join("\n"));
    text = text.replacen("[dependencies]\n", &dependencies, 1);
    if !FEATURES.iter().all(|f| text.contains(&format!("\"{f}\""))) || !text.contains(&dependencies)
    {
        bail!("the new app's Cargo.toml is not laid out as expected");
    }
    fs::write(&manifest, text)?;
    Ok(app)
}

/// Copy the directories of `from` into the app's `src/`, declaring each new
/// file in the `mod.rs` beside it.
fn overlay(from: &Path, app: &Path) -> eyre::Result<()> {
    for entry in fs::read_dir(from)? {
        let dir = entry?.path();
        if dir.is_dir() {
            copy(
                &dir,
                &app.join("src").join(dir.file_name().unwrap_or_default()),
            )?;
        }
    }
    Ok(())
}

fn copy(from: &Path, to: &Path) -> eyre::Result<()> {
    fs::create_dir_all(to)?;
    let index = to.join("mod.rs");
    for entry in fs::read_dir(from)? {
        let path = entry?.path();
        let target = to.join(path.file_name().unwrap_or_default());
        if path.is_dir() {
            copy(&path, &target)?;
            continue;
        }
        fs::copy(&path, &target)?;
        if path.extension().is_some_and(|e| e == "rs") {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let mods = fs::read_to_string(&index)?;
            fs::write(&index, format!("{mods}\npub mod {stem};\n"))?;
        }
    }
    Ok(())
}

/// Write the modules that have not failed: `src/skill/` and `tests/skill/`.
fn write_modules(
    app: &Path,
    modules: &[Module],
    failed: &BTreeMap<String, String>,
) -> eyre::Result<()> {
    for (test, dir) in [(false, "src/skill"), (true, "tests/skill")] {
        let dir = app.join(dir);
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        // `super::user::User` in a model's file.
        let mut index = if test {
            String::new()
        } else {
            "#[allow(unused_imports)]\nuse crate::models::*;\n".to_string()
        };
        for module in modules
            .iter()
            .filter(|m| m.test == test && !failed.contains_key(&m.name))
        {
            let _ = writeln!(index, "mod {};", module.name);
            fs::write(dir.join(format!("{}.rs", module.name)), &module.source)?;
        }
        let main = if test { "main.rs" } else { "mod.rs" };
        fs::write(dir.join(main), index)?;
    }
    let lib = app.join("src/lib.rs");
    let text = fs::read_to_string(&lib)?;
    if !text.contains("mod skill;") {
        fs::write(&lib, format!("{text}\nmod skill;\n"))?;
    }
    Ok(())
}

/// `cargo check` the app and its tests. Returns each rejected snippet's module
/// with the compiler's first error.
fn compile(project_dir: &Path, app: &Path) -> eyre::Result<BTreeMap<String, String>> {
    let output = duct::cmd!(
        "cargo",
        "check",
        "--lib",
        "--tests",
        "--message-format=json"
    )
    .dir(app)
    .env(
        "CARGO_TARGET_DIR",
        project_dir.canonicalize()?.join("target/agent-skill"),
    )
    .stdout_capture()
    .unchecked()
    .run()?;
    let ours = Regex::new(r"(?:src|tests)/skill/(\w+)\.rs$")?;
    let mut failed = BTreeMap::new();
    let mut elsewhere = Vec::new();
    for message in String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        if message.pointer("/message/level").and_then(Value::as_str) != Some("error") {
            continue;
        }
        let text = message
            .pointer("/message/message")
            .and_then(Value::as_str)
            .unwrap_or_default();
        // Where the error is, or else what it is about: a method defined twice
        // is reported on the first of the two.
        let named = |primary: bool| -> BTreeSet<String> {
            message
                .pointer("/message/spans")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|s| !primary || s.get("is_primary").and_then(Value::as_bool) == Some(true))
                .filter_map(|s| ours.captures(s.get("file_name")?.as_str()?))
                .map(|c| c[1].to_string())
                .collect()
        };
        let mut modules = named(true);
        if modules.is_empty() {
            modules = named(false);
        }
        if modules.is_empty() && !text.starts_with("aborting") {
            let rendered = message.pointer("/message/rendered").and_then(Value::as_str);
            elsewhere.push(rendered.unwrap_or(text).to_string());
        }
        for module in modules {
            failed.entry(module).or_insert_with(|| text.to_string());
        }
    }
    if failed.is_empty() && !output.status.success() {
        bail!(
            "the app did not build, and not because of a snippet:\n{}",
            elsewhere.join("\n")
        );
    }
    Ok(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_found_with_their_line() {
        let found = blocks("a.md", "text\n```rust\nlet a = 1;\n```\n```sh\nls\n```\n");
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].line, found[0].code.as_str()), (2, "let a = 1;\n"));
    }

    #[test]
    fn a_snippet_is_put_in_its_context() {
        let snippets = blocks(
            "a.md",
            "```rust\nlet a = 1;\n```\n```rust\nfn b() {}\n```\n",
        );
        let contexts = contexts("about\n=== a.md: let a\nfn f() {\n{{snippet}}\n}\n").unwrap();
        let modules = modules(&snippets, &contexts).unwrap();
        assert!(modules[0].source.contains("fn f() {\nlet a = 1;\n}"));
        assert_eq!(modules[0].name, "a_1");
        assert!(modules[1]
            .source
            .ends_with("use loco_rs::prelude::*;\nfn b() {}"));
    }

    #[test]
    fn a_context_nothing_uses_is_an_error() {
        let contexts = contexts("=== a.md: gone\n{{snippet}}\n").unwrap();
        assert!(modules(&[], &contexts).is_err());
    }
}
