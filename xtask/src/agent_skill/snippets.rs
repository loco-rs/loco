//! Compiles every ` ```rust ` block of `skills/loco/`, or of the website's
//! docs, inside a fresh app.
//!
//! A reader copies these snippets into an app that `loco new` made, so that is
//! where they have to build. The app comes from this checkout's `loco new`;
//! `xtask/skill-app/` adds the models and controllers the pages talk about,
//! `xtask/docs-app/` those only the website names, and the `contexts.txt` of
//! each says what surrounds a snippet that is a few lines of a handler or one
//! method of a trait.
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

/// A tree of pages whose snippets are compiled together, in one app.
pub struct Book {
    /// The directory of the pages.
    pages: &'static str,
    /// The files the app gets, from the repository's root; `contexts.txt` is in
    /// the last.
    apps: &'static [&'static str],
    /// Where the app is made, under `target/agent-skill`.
    work: &'static str,
    /// The features beyond a new app's that a page tells the reader to turn on.
    features: &'static [&'static str],
    /// The dependencies a page tells the reader to add.
    dependencies: &'static [&'static str],
    /// The same for `[dev-dependencies]`.
    dev_dependencies: &'static [&'static str],
}

/// The agent skill, `skills/loco/`.
pub const SKILL: Book = Book {
    pages: super::SKILL_DIR,
    apps: &["xtask/skill-app"],
    work: "snippet-check",
    features: &["oauth"],
    dependencies: &["thiserror = \"2\""],
    dev_dependencies: &[],
};

/// The website's docs.
pub const DOCS: Book = Book {
    pages: "website/src/content/docs",
    apps: &["xtask/skill-app", "xtask/docs-app"],
    work: "docs-check",
    features: &[
        "oauth",
        "notifications",
        "testing-html",
        "storage-s3",
        "storage-azure",
        "storage-gcs",
    ],
    dependencies: &[
        "thiserror = \"2\"",
        "futures-util = \"0.3\"",
        "reqwest = \"0.12\"",
    ],
    dev_dependencies: &["axum-test = \"17\""],
};

/// What the fence of a block that is no Rust by itself says, with the reason.
/// The syntax check passes it over; here it is compiled if a context completes
/// it.
const FRAGMENT: &str = "no-syntax-check";

/// The start of an `impl Hooks`, for `{{hooks}}`; the snippet closes it.
const HOOKS: &str = "struct SkillApp;\nimpl loco_rs::app::Hooks for SkillApp {";

/// The methods an app's `impl Hooks` has to have.
const REQUIRED_HOOKS: [(&str, &str); 3] = [
    ("app_name", "fn app_name() -> &'static str { \"skill\" }"),
    ("routes", "fn routes(_: &mut RouteSet) {}"),
    (
        "migrations",
        "fn migrations() -> loco_rs::orm::migrate::Migrations { crate::migrations::all() }",
    ),
];

/// The app's `impl Hooks`, of which a page shows the methods it is about.
const APP_HOOKS: &str = "impl Hooks for App {";

/// Instead of a page, in `contexts.txt`: what holds for all of them.
const EVERY_PAGE: &str = "*";

/// `=== *: values`: what a snippet of a few statements may use, one to a line.
const VALUES: &str = "values";

/// One ` ```rust ` block.
struct Snippet {
    /// Relative to the book's `pages`.
    file: String,
    line: usize,
    code: String,
    /// The fence carries [`FRAGMENT`].
    fragment: bool,
}

/// What surrounds the snippet of `file` that contains `needle`, or without one
/// every snippet of `file` that has no context of its own.
struct Context {
    file: String,
    needle: Option<String>,
    test: bool,
    text: String,
}

/// Compile every snippet of `book`, or only of the pages whose path contains
/// `only`.
///
/// # Errors
///
/// Returns every snippet the compiler rejects, with its errors.
pub fn check(project_dir: &Path, book: &Book, only: Option<&str>) -> eyre::Result<()> {
    let wanted = |file: &str| only.is_none_or(|only| file.contains(only));
    let mut snippets = snippets(&project_dir.join(book.pages))?;
    snippets.retain(|s| wanted(&s.file));
    let own = book.apps.last().ok_or_else(|| eyre!("a book has an app"))?;
    let mut contexts = contexts(&fs::read_to_string(
        project_dir.join(own).join("contexts.txt"),
    )?);
    contexts.retain(|c| c.file == EVERY_PAGE || wanted(&c.file));
    let modules = modules(&snippets, &contexts)?;
    let app = fresh_app(project_dir, book)?;
    // Files go in with the features and tables the pages have introduced.
    for files in book.apps {
        overlay(&project_dir.join(files), &app)?;
    }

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
        "snippet check: {} of {} snippets failed, {} fragments not compiled",
        failures.len(),
        modules.len(),
        snippets.len() - modules.len()
    );
    if failures.is_empty() {
        return Ok(());
    }
    let list: Vec<_> = failures
        .iter()
        .map(|(name, errors)| {
            let place = modules
                .iter()
                .find(|m| &m.name == name)
                .map_or("", |m| m.place.as_str());
            format!("{}/{place}: {}", book.pages, errors.join("\n    "))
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
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "md" || e == "mdx") {
                files.push(path);
            }
        }
    }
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
                    fragment: trimmed.contains(FRAGMENT),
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

fn contexts(text: &str) -> Vec<Context> {
    let mut out: Vec<Context> = Vec::new();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("=== ") {
            let (place, in_test) = head
                .strip_suffix(" [test]")
                .map_or((head, false), |h| (h, true));
            let (file, needle) = place
                .split_once(": ")
                .map_or((place, None), |(f, n)| (f, Some(n.to_string())));
            out.push(Context {
                file: file.into(),
                needle,
                test: in_test,
                text: String::new(),
            });
        } else if let Some(context) = out.last_mut() {
            let _ = writeln!(context.text, "{line}");
        }
    }
    out
}

/// A snippet in its context, as a file of the app.
struct Module {
    name: String,
    /// `<file>:<line>`.
    place: String,
    test: bool,
    source: String,
}

fn modules(snippets: &[Snippet], contexts: &[Context]) -> eyre::Result<Vec<Module>> {
    let mut used = BTreeSet::new();
    let mut out = Vec::new();
    for snippet in snippets {
        let of_file = || {
            contexts
                .iter()
                .enumerate()
                .filter(|(_, c)| c.file == snippet.file)
        };
        let mut found = of_file().filter_map(|(i, c)| {
            let needle = c.needle.as_ref()?;
            snippet.code.contains(needle).then_some((i, c, needle))
        });
        let own = found.next().map(|(i, c, _)| (i, c));
        if let Some((.., needle)) = found.next() {
            bail!(
                "{}:{}: two contexts match; `{needle}` is in more than one snippet",
                snippet.file,
                snippet.line,
            );
        }
        if snippet.fragment && own.is_none() {
            continue;
        }
        let context = own.or_else(|| of_file().find(|(_, c)| c.needle.is_none()));
        used.extend(context.map(|(i, _)| i));
        let context = context.map(|(_, c)| c);
        let stem = snippet
            .file
            .trim_end_matches('x')
            .trim_end_matches(".md")
            .replace(['/', '-', '.'], "_");
        let test = context.is_some_and(|c| c.test)
            || snippet.code.contains("loco_rs::testing::")
            || snippet.code.contains("#[tokio::test]");
        let every = |needle: Option<&str>, test: bool| {
            contexts
                .iter()
                .find(|c| c.file == EVERY_PAGE && c.needle.as_deref() == needle && c.test == test)
                .map_or("", |c| c.text.as_str())
        };
        let names = if is_a_file(&snippet.code) {
            ""
        } else {
            every(None, test)
        };
        let surrounding = Surrounding {
            context: context.map_or("{{snippet}}", |c| c.text.as_str()),
            own: own.is_some(),
            names,
            values: every(Some(VALUES), test),
        };
        out.push(Module {
            name: format!("{stem}_{}", snippet.line),
            place: format!("{}:{}", snippet.file, snippet.line),
            test,
            source: source(&snippet.code, &surrounding, test),
        });
    }
    if let Some((_, unused)) = contexts
        .iter()
        .enumerate()
        .find(|(i, c)| c.file != EVERY_PAGE && !used.contains(i))
    {
        bail!(
            "contexts.txt: no snippet in {} contains `{}`",
            unused.file,
            unused.needle.as_deref().unwrap_or("anything")
        );
    }
    Ok(out)
}

/// A block that begins with the prelude's import and is all items shows a whole
/// file: it has to show the app's own imports as well.
fn is_a_file(code: &str) -> bool {
    ["loco_rs::prelude::*", "loco_rs::testing::prelude::*"]
        .iter()
        .any(|prelude| code.contains(prelude))
        && syn::parse_file(code).is_ok()
}

/// What a snippet is put in.
struct Surrounding<'a> {
    context: &'a str,
    /// The context is for this snippet alone.
    own: bool,
    /// Items every snippet that is not a whole file may name.
    names: &'a str,
    /// The arguments of the function a few statements are put in.
    values: &'a str,
}

fn source(code: &str, surrounding: &Surrounding<'_>, test: bool) -> String {
    // Inner attributes and docs only parse at the top of a file.
    let (attributes, code): (Vec<_>, Vec<_>) = code
        .lines()
        .partition(|line| line.starts_with("#![") || line.starts_with("//!"));
    let code = with_required_hooks(&code.join("\n"));
    let wrapped = |extra: &str| {
        if syn::parse_file(&code).is_ok() {
            code.clone()
        } else {
            in_a_function(&code, surrounding.values, extra)
        }
    };
    let body = Regex::new(r"\{\{body ?([^}]*)\}\}").expect("a valid pattern");
    let mut file = body
        .replace_all(surrounding.context, |c: &regex::Captures<'_>| {
            wrapped(&c[1])
        })
        .into_owned();
    let snippet = if surrounding.own {
        code.clone()
    } else {
        wrapped("")
    };
    file = with_required_hooks(
        &file
            .replace("{{hooks}}", HOOKS)
            .replace("{{snippet}}", &snippet),
    );
    // The one of the tests holds it.
    if !test {
        file.insert_str(0, "use loco_rs::prelude::*;\n");
    }
    format!(
        "#![allow(warnings, clippy::all)]\n{}\n{}{file}",
        attributes.join("\n"),
        surrounding.names
    )
}

/// A few statements, in a function that has `values` and `extra` as arguments;
/// one in `extra` replaces the value of the same name.
fn in_a_function(code: &str, values: &str, extra: &str) -> String {
    let mut arguments: Vec<_> = if values.is_empty() {
        vec!["ctx: AppContext"]
    } else {
        values.lines().filter(|l| !l.is_empty()).collect()
    };
    let name = |argument: &str| -> String {
        let name = argument.split(':').next().unwrap_or_default();
        name.trim_start_matches("mut ").to_string()
    };
    let replaced: Vec<_> = extra.split(", ").map(name).collect();
    arguments.retain(|a| !replaced.contains(&name(a)));
    if !extra.is_empty() {
        arguments.push(extra);
    }
    // The last expression of a function a page shows the end of.
    let ends = syn::parse_str::<syn::Block>(&format!("{{\n{code}\n}}"))
        .is_ok_and(|b| matches!(b.stmts.last(), Some(syn::Stmt::Expr(_, None))));
    format!(
        "async fn body({}) -> Result<()> {{\n{code}\n{}\nOk(())\n}}",
        arguments.join(", "),
        if ends { ";" } else { "" }
    )
}

/// The rest of an `impl Hooks` that shows only some of its methods.
fn with_required_hooks(code: &str) -> String {
    let (start, app) = if let Some(at) = code.find(APP_HOOKS) {
        (at + APP_HOOKS.len(), true)
    } else if let Some(at) = code.find(HOOKS) {
        (at + HOOKS.len(), false)
    } else {
        return code.to_string();
    };
    let missing: Vec<_> = REQUIRED_HOOKS
        .iter()
        .filter(|(name, text)| !code.contains(&format!("fn {name}(")) && !code.contains(text))
        .map(|(_, text)| *text)
        .collect();
    // What is already in the app's `src/app.rs`.
    let imported = Regex::new(r"(?m)^\s*use [^;]*\bHooks\b").expect("a valid pattern");
    let import = if app && !imported.is_match(code) {
        "use loco_rs::app::Hooks;\n"
    } else {
        ""
    };
    let declared = if app && !code.contains("struct App;") {
        "struct App;\n"
    } else {
        ""
    };
    format!(
        "{import}{declared}{}\n{}{}",
        &code[..start],
        missing.join("\n"),
        &code[start..]
    )
}

/// A new server-rendered app with a database, the starter most recipes name.
fn fresh_app(project_dir: &Path, book: &Book) -> eyre::Result<PathBuf> {
    let project_dir = project_dir.canonicalize()?;
    let work = project_dir.join("target/agent-skill").join(book.work);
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
    let features = format!("\"{}\", ", book.features.join("\", \""));
    text = text.replacen(
        "features = [\"sqlite\"",
        &format!("features = [{features}\"sqlite\""),
        1,
    );
    let tables = [
        ("[dependencies]\n", book.dependencies),
        ("[dev-dependencies]\n", book.dev_dependencies),
    ]
    .map(|(table, lines)| (table, format!("{table}{}\n", lines.join("\n"))));
    for (table, with_lines) in &tables {
        text = text.replacen(table, with_lines, 1);
    }
    if !book
        .features
        .iter()
        .all(|f| text.contains(&format!("\"{f}\"")))
        || !tables.iter().all(|(_, lines)| text.contains(lines))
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
        } else if dir.extension().is_some_and(|e| e == "rs") {
            fs::copy(
                &dir,
                app.join("src").join(dir.file_name().unwrap_or_default()),
            )?;
            let lib = app.join("src/lib.rs");
            let stem = dir.file_stem().unwrap_or_default().to_string_lossy();
            let mods = fs::read_to_string(&lib)?;
            fs::write(&lib, format!("{mods}\npub mod {stem};\n"))?;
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
            // A later overlay may bring a fuller version of the same file.
            if !mods.contains(&format!("\npub mod {stem};\n")) {
                fs::write(&index, format!("{mods}\npub mod {stem};\n"))?;
            }
        }
    }
    Ok(())
}

/// Write the modules that have not failed: `src/skill/` and `tests/skill/`.
fn write_modules(
    app: &Path,
    modules: &[Module],
    failed: &BTreeMap<String, Vec<String>>,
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
/// with the compiler's errors.
fn compile(project_dir: &Path, app: &Path) -> eyre::Result<BTreeMap<String, Vec<String>>> {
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
    let mut failed: BTreeMap<String, Vec<String>> = BTreeMap::new();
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
                .filter_map(module_of)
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
            failed.entry(module).or_default().push(text.to_string());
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

/// The snippet a span is in; for one in a macro's body, that of the call.
fn module_of(span: &Value) -> Option<String> {
    let mut span = Some(span);
    while let Some(at) = span {
        let file = Path::new(at.get("file_name")?.as_str()?);
        if file.parent().is_some_and(|dir| dir.ends_with("skill")) {
            return Some(file.file_stem()?.to_str()?.to_string());
        }
        span = at.pointer("/expansion/span");
    }
    None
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
        let contexts = contexts("about\n=== a.md: let a\nfn f() {\n{{snippet}}\n}\n");
        let modules = modules(&snippets, &contexts).unwrap();
        assert!(modules[0].source.contains("fn f() {\nlet a = 1;\n}"));
        assert_eq!(modules[0].name, "a_1");
        assert!(modules[1]
            .source
            .ends_with("use loco_rs::prelude::*;\nfn b() {}"));
    }

    #[test]
    fn a_page_context_and_a_body_are_the_default() {
        let snippets = blocks(
            "a.mdx",
            "```rust\nrun().await?;\n```\n```rust\nfn b() {}\n```\n\
             ```rust no-syntax-check=\"a line\"\nfn c()\n```\n",
        );
        let contexts = contexts(
            "=== a.mdx\nuse a::*;\n{{snippet}}\n=== a.mdx: fn b\nmod own {}\n{{snippet}}\n",
        );
        let modules = modules(&snippets, &contexts).unwrap();
        assert_eq!(modules.len(), 2, "a fragment without a context is left out");
        assert!(modules[0].source.contains("use a::*;\nasync fn body("));
        assert!(modules[1].source.contains("mod own {}\nfn b() {}"));
    }

    #[test]
    fn a_context_nothing_uses_is_an_error() {
        let contexts = contexts("=== a.md: gone\n{{snippet}}\n");
        assert!(modules(&[], &contexts).is_err());
    }

    fn only(markdown: &str, context: &str) -> Module {
        let snippets = blocks("a.md", markdown);
        let mut modules = modules(&snippets, &contexts(context)).unwrap();
        assert_eq!(modules.len(), 1);
        modules.remove(0)
    }

    const EVERY: &str = "=== *\nuse crate::models::*;\n=== *: values\nctx: AppContext\nid: i64\n";

    #[test]
    fn a_few_statements_get_the_names_and_values_of_every_page() {
        let module = only("```rust\nlet a = id;\n```\n", EVERY);
        assert!(module.source.contains("use crate::models::*;"));
        assert!(module
            .source
            .contains("async fn body(ctx: AppContext, id: i64) -> Result<()> {\nlet a = id;"));
    }

    #[test]
    fn a_whole_file_has_to_import_the_items_of_the_app() {
        let module = only("```rust\nuse loco_rs::prelude::*;\nfn a() {}\n```\n", EVERY);
        assert!(!module.source.contains("use crate::models::*;"));
    }

    #[test]
    fn a_body_adds_and_replaces_values() {
        let module = only(
            "```rust\nlet a = id;\n```\n",
            &format!("{EVERY}=== a.md: let a\n{{{{body id: String, n: Option<u8>}}}}\n"),
        );
        assert!(module
            .source
            .contains("async fn body(ctx: AppContext, id: String, n: Option<u8>)"));
    }

    #[test]
    fn a_fragment_is_compiled_when_a_context_names_it() {
        let module = only(
            "```rust no-syntax-check=\"fields\"\npub a: i64,\n```\n",
            "=== a.md: pub a\nstruct A {\n{{snippet}}\n}\n",
        );
        assert!(module.source.contains("struct A {\npub a: i64,\n}"));
    }

    #[test]
    fn two_contexts_for_one_snippet_are_an_error() {
        let snippets = blocks("a.md", "```rust\nfn a() {}\nfn b() {}\n```\n");
        let contexts = contexts("=== a.md: fn a\n{{snippet}}\n=== a.md: fn b\n{{snippet}}\n");
        assert!(modules(&snippets, &contexts).is_err());
    }

    #[test]
    fn an_impl_of_hooks_shows_only_the_methods_it_is_about() {
        let module = only(
            "```rust\nimpl Hooks for App {\n    fn routes(routes: &mut RouteSet) {}\n}\n```\n",
            "",
        );
        assert!(module.source.contains("struct App;"));
        assert!(module.source.contains("fn app_name("));
        assert_eq!(module.source.matches("fn routes(").count(), 1);
        syn::parse_file(&module.source).unwrap();
    }

    #[test]
    fn inner_attributes_and_docs_stay_at_the_top() {
        let module = only(
            "```rust\n//! About.\n#![allow(dead_code)]\nfn a() {}\n```\n",
            EVERY,
        );
        syn::parse_file(&module.source).unwrap();
    }

    #[test]
    fn an_error_in_a_macro_belongs_to_the_snippet_that_calls_it() {
        let span: Value = serde_json::json!({
            "file_name": "/registry/macros.rs",
            "expansion": { "span": {
                "file_name": "src/skill/a_1.rs",
                "expansion": null
            }}
        });
        assert_eq!(module_of(&span), Some("a_1".to_string()));
    }
}
