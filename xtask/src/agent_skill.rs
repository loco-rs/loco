//! Keeps the `loco` agent skill correct and single-sourced.
//!
//! # Why this exists
//!
//! Coding agents are not trained on Loco. Left to themselves they either invent
//! plausible-but-nonexistent APIs (`loco_rs::app::AppState`, `loco_rs::db::Pool`)
//! or burn dozens of turns grepping ~36k lines of framework source to answer
//! "does this symbol exist and what is it called?".
//!
//! `skills/loco/` answers both, and this command owns the two parts of it that
//! a human cannot be trusted to maintain (with `cli.md`, the command
//! reference, read from the command line parser):
//!
//! 1. **`api-index.md`** — the crate's public surface, derived from rustdoc
//!    JSON. A hand-written API list would rot within one release.
//! 2. **The copy shipped into generated apps.** The skill has to reach app
//!    authors, who do not have this repo — so `loco new` writes it into every
//!    app. Maintaining that copy by hand would recreate the exact divergence
//!    this command exists to prevent (the two `AGENTS.md` files already did).
//!
//! `--check` fails CI when either has drifted.
//!
//! # Requirements
//!
//! rustdoc JSON is nightly-only (`-Zunstable-options`), and the toolchain must
//! be at or above the workspace MSRV or the crate will not build under it.
//! Both are verified up front — a silently-skipped regeneration would let the
//! index rot invisibly, which is the exact failure this module exists to
//! prevent.
//!
//! The toolchain defaults to `nightly`; set `LOCO_RUSTDOC_TOOLCHAIN` to pin a
//! dated one, e.g.
//! `LOCO_RUSTDOC_TOOLCHAIN=nightly-2026-12-13 cargo xtask agent-skill --check`.

use std::{
    collections::BTreeMap,
    // Writing into a `String` is infallible — the `Result` exists only to
    // satisfy the trait — so the `write!` calls in `emit` discard it.
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;

pub mod imports;
mod names;
pub mod snippets;

use names::{Load, Modules, Name, Names, Needs};

/// The canonical skill directory, relative to the project root.
const SKILL_DIR: &str = "skills/loco";

/// The crates an agent needs in order to write a Loco app, and where each
/// one's index is written.
///
/// A Loco app is Loco *plus its ORM* — loco-orm is not an implementation
/// detail the framework hides, it is API the author writes directly (as
/// `loco_rs::orm`). Indexing only `loco_rs` left the larger half undocumented,
/// and eval submissions failed on query builders that no amount of Loco
/// documentation could have prevented. Axum is deliberately absent: models
/// already know it well, and every file added here is context spent.
///
/// loco-orm is not indexed with `--all-features`: that would add the `guide`
/// feature's bookstore models, which are documentation fixtures, not API.
const CRATES: &[Crate] = &[
    Crate {
        package: "loco-rs",
        // The framework, and the test helpers the published crate adds to it.
        parts: &["loco-core", "loco-rs"],
        stem: "loco_rs",
        out: "skills/loco/api-index.md",
        features: Features::All,
        always: &[],
        root: "loco_rs",
        style: Style::FULL,
    },
    Crate {
        package: "loco-orm",
        parts: &["loco-orm"],
        stem: "loco_orm",
        out: "skills/loco/orm-index.md",
        features: Features::DefaultAnd("console"),
        // Either database feature of loco-rs turns these on.
        always: &["yaml", "msgpack", "encryption", "fixtures"],
        root: "loco_rs::orm",
        style: Style::COMPACT,
    },
];

/// One indexed crate.
struct Crate {
    /// The crate apps depend on.
    package: &'static str,
    /// The packages its public items are defined in, all with the library name `stem`.
    parts: &'static [&'static str],
    /// The crate's file stem, as rustdoc names its JSON output.
    stem: &'static str,
    /// Where the index is written, relative to the project root.
    out: &'static str,
    features: Features,
    /// The crate's features an app cannot turn off, so the index does not
    /// mention them.
    always: &'static [&'static str],
    /// The path apps name the crate by.
    root: &'static str,
    style: Style,
}

/// The features a crate is documented with.
#[derive(Clone, Copy)]
enum Features {
    All,
    DefaultAnd(&'static str),
}

/// How much of each entry an index spells out.
///
/// loco-orm's surface is several times loco-rs's, and rendered in full its
/// index was ~640 KB — more context than an agent can afford to load for a
/// lookup. The compact style keeps every name and parameter list (the facts
/// that stop an agent guessing) and drops the prose and bounds around them.
#[derive(Clone, Copy)]
struct Style {
    /// Cut each summary to its first sentence instead of its first line.
    first_sentence: bool,
    /// Render a function's `where` clause after its signature.
    where_clauses: bool,
    /// A type with more methods than this lists them one bare line each,
    /// grouped under the trait or `impl` block they come from.
    group_methods_over: Option<usize>,
}

impl Style {
    const FULL: Self = Self {
        first_sentence: false,
        where_clauses: true,
        group_methods_over: None,
    };
    const COMPACT: Self = Self {
        first_sentence: true,
        where_clauses: false,
        group_methods_over: Some(20),
    };
}

/// Where `loco new` picks the skill up from, relative to the project root.
///
/// `.claude/skills/` is the Agent Skills convention for Claude Code. `loco new`
/// also copies it to `.agents/skills/` (the location Zed, Cursor and other
/// clients read), so this is the only tree kept in the repo; the generated
/// app's `AGENTS.md` points at both.
const SHIPPED_DIR: &str = "loco-new/base_template/.claude/skills/loco";

/// Items whose paths start with these segments are implementation surface that
/// an app author never names directly.
const SKIP_PREFIXES: &[&str] = &["tests", "testing::prelude::__"];

/// Regenerate the API index and mirror the skill into the app template.
///
/// # Errors
///
/// Returns an error if the nightly toolchain is missing or below MSRV, if
/// rustdoc fails, or — in `check` mode — if either the index or the shipped
/// copy is stale.
pub fn run(project_dir: &Path, check: bool) -> eyre::Result<()> {
    for Crate {
        package,
        parts,
        stem,
        out,
        features,
        always,
        root,
        style,
    } in CRATES
    {
        let docs = parts
            .iter()
            .map(|part| {
                let json = rustdoc_json(project_dir, part, stem, *features)?;
                // Nested generic types in rustdoc's output pass serde_json's 128 levels.
                let mut parser = serde_json::Deserializer::from_str(&json);
                parser.disable_recursion_limit();
                let doc: Value = parser
                    .into_iter()
                    .next()
                    .ok_or_else(|| eyre::eyre!("rustdoc wrote no JSON for {part}"))??;
                Ok(doc)
            })
            .collect::<eyre::Result<Vec<_>>>()?;
        let rendered = render(
            &docs,
            &|file| fs::read_to_string(project_dir.join(file)),
            package,
            root,
            always,
            *style,
        )?;

        let target = project_dir.join(out);
        if check {
            let existing = fs::read_to_string(&target).unwrap_or_default();
            if existing.trim() != rendered.trim() {
                eyre::bail!(
                    "{out} is stale — {package}'s public API changed. \
                     Regenerate with `cargo xtask agent-skill` and commit the result."
                );
            }
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&target, &rendered)?;
            println!(
                "agent-skill: wrote {} ({} bytes)",
                target.display(),
                rendered.len()
            );
        }
    }

    cli_reference(project_dir, check)?;
    mirror(project_dir, check)?;
    root_agents_md(project_dir, check)?;
    Ok(())
}

/// Regenerate the command references from the command line parser: `cli.md`,
/// and the copy `loco new` gives an app without a database.
///
/// The parser is private to loco-core, so its own tests write (or check) the
/// files, each built with the features its reader has.
fn cli_reference(project_dir: &Path, check: bool) -> eyre::Result<()> {
    let references: [(&str, &[&str]); 3] = [
        ("the_skill_describes_this_command_line", &["--all-features"]),
        (
            "the_skill_of_an_app_without_a_database_describes_this_command_line",
            &["--no-default-features", "--features", "cli"],
        ),
        (
            "the_skill_of_an_app_without_a_database_describes_this_command_line",
            &["--no-default-features", "--features", "cli,sqlite"],
        ),
    ];
    for (name, features) in references {
        let mut args = vec!["test", "-q", "-p", "loco-core", "--lib"];
        args.extend(features);
        args.push(name);
        let mut test = duct::cmd("cargo", args).dir(project_dir).stdout_null();
        if !check {
            test = test.env("LOCO_UPDATE_SKILLS", "1");
        }
        test.run().map_err(|e| {
            eyre::eyre!("a command reference is stale or could not be written ({name}): {e}")
        })?;
    }
    Ok(())
}

/// Regenerate the repo-root `AGENTS.md` from the skill's `SKILL.md`.
///
/// The root guide and the skill router answer the same question for the same
/// reader, and keeping them as two hand-written files is what let the root one
/// drift — it still claimed to target Loco 1.0 several releases later.
/// Deriving it removes the possibility.
fn root_agents_md(project_dir: &Path, check: bool) -> eyre::Result<()> {
    let skill = fs::read_to_string(project_dir.join(SKILL_DIR).join("SKILL.md"))?;

    // Strip the YAML frontmatter: it configures skill loading and means
    // nothing to someone reading AGENTS.md directly.
    let body = skill
        .strip_prefix("---")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map_or(skill.as_str(), |(_, body)| body)
        .trim_start();

    // Absolute URLs, because this file is served at <https://loco.rs/AGENTS.md>
    // as well as read in-repo, and a repo-relative link is a dead end there.
    let rendered = format!(
        "<!-- GENERATED by `cargo xtask agent-skill` from skills/loco/SKILL.md. \
         Do not edit by hand. -->\n\n{body}\n\
         ---\n\n\
         ## Where these files are\n\n\
         The files referenced above are published at \
         <https://loco.rs/skills/loco/> — for example\n\
         <https://loco.rs/skills/loco/doctrine.md> and \
         <https://loco.rs/skills/loco/api-index.md>.\n\n\
         They also live in `skills/loco/` in the \
         [loco repository](https://github.com/loco-rs/loco), and `loco new` writes\n\
         them into every generated app under `.claude/skills/loco/` (Claude Code) and\n\
         `.agents/skills/loco/` (Zed, Cursor and other Agent Skills clients), matched to that\n\
         app's `loco-rs` version. If you are working inside a Loco app, prefer that\n\
         local copy — it cannot be out of step with the crate the app compiles\n\
         against.\n"
    );

    let target = project_dir.join("AGENTS.md");
    if check {
        if fs::read_to_string(&target).unwrap_or_default().trim() != rendered.trim() {
            eyre::bail!("AGENTS.md is stale. Run `cargo xtask agent-skill` and commit the result.");
        }
        return Ok(());
    }
    fs::write(&target, &rendered)?;
    println!("agent-skill: wrote AGENTS.md from SKILL.md");
    Ok(())
}

/// Mirror `skills/loco/` into the app template so `loco new` ships it.
fn mirror(project_dir: &Path, check: bool) -> eyre::Result<()> {
    let src = project_dir.join(SKILL_DIR);
    let dst = project_dir.join(SHIPPED_DIR);

    let mut files = Vec::new();
    collect(&src, &src, &mut files)?;
    files.sort();

    if check {
        let mut shipped = Vec::new();
        if dst.exists() {
            collect(&dst, &dst, &mut shipped)?;
        }
        shipped.sort();
        if shipped != files {
            eyre::bail!(
                "{SHIPPED_DIR} does not match {SKILL_DIR} (file set differs). \
                 Run `cargo xtask agent-skill` and commit the result."
            );
        }
        for rel in &files {
            if fs::read(src.join(rel))? != fs::read(dst.join(rel))? {
                eyre::bail!(
                    "{SHIPPED_DIR}/{} is stale. Run `cargo xtask agent-skill` \
                     and commit the result.",
                    rel.display()
                );
            }
        }
        println!("agent-skill: up to date ({} files)", files.len());
        return Ok(());
    }

    // Remove first, so a file deleted from the source does not linger in the
    // shipped copy — the failure mode a plain overwrite would miss.
    if dst.exists() {
        fs::remove_dir_all(&dst)?;
    }
    for rel in &files {
        let out = dst.join(rel);
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src.join(rel), out)?;
    }
    println!(
        "agent-skill: mirrored {} files into {SHIPPED_DIR}",
        files.len()
    );
    Ok(())
}

/// Collect every file under `dir`, as paths relative to `root`.
fn collect(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> eyre::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(root, &path, out)?;
        } else {
            out.push(path.strip_prefix(root)?.to_path_buf());
        }
    }
    Ok(())
}

/// Build the crate's rustdoc JSON, returning its contents.
fn rustdoc_json(
    project_dir: &Path,
    package: &str,
    stem: &str,
    features: Features,
) -> eyre::Result<String> {
    let toolchain =
        std::env::var("LOCO_RUSTDOC_TOOLCHAIN").unwrap_or_else(|_| "nightly".to_string());
    let version = duct::cmd!("rustc", format!("+{toolchain}"), "--version")
        .read()
        .map_err(|e| {
            eyre::eyre!("the `{toolchain}` toolchain is required for rustdoc JSON: {e}. Run `rustup install {toolchain}`.")
        })?;
    println!("api-index: using {}", version.trim());

    let mut args = vec![
        format!("+{toolchain}"),
        "rustdoc".into(),
        "-p".into(),
        package.to_string(),
        "--lib".into(),
    ];
    match features {
        Features::All => args.push("--all-features".into()),
        Features::DefaultAnd(feature) => args.push(format!("--features={feature}")),
    }
    args.extend(
        ["--", "-Zunstable-options", "--output-format", "json"]
            .iter()
            .map(|a| (*a).to_string()),
    );
    // Packages with one library name write one file, so a package Cargo calls fresh may have had
    // its file overwritten. A new flag makes rustdoc run every time.
    args.push(format!("--cfg=api_index_{}", std::process::id()));

    duct::cmd("cargo", &args)
        .dir(project_dir)
        .run()
        .map_err(|e| {
            eyre::eyre!(
                "rustdoc failed: {e}. If this is a `rustc <version> is not supported` error, the \
             installed nightly is below the workspace MSRV — run `rustup update nightly`."
            )
        })?;

    let target = std::env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into());
    let out = project_dir.join(target).join(format!("doc/{stem}.json"));
    fs::read_to_string(&out).map_err(|e| {
        eyre::eyre!(
            "rustdoc reported success but {} is missing: {e}",
            out.display()
        )
    })
}

/// One documented public item.
///
/// `module` and `owner` are kept separate rather than folded into a single
/// path, because the emitted document nests type sections *inside* their
/// module. Deriving the module by trimming the last path segment would treat
/// `controller::ErrorDetail::new` as living in a module called
/// `controller::ErrorDetail`, splitting `controller` into many fragments.
struct Item {
    kind: &'static str,
    /// The module the item lives in, e.g. `controller::app_routes`.
    module: String,
    /// The type an inherent method hangs off, if any.
    owner: Option<String>,
    name: String,
    signature: Option<String>,
    /// The function's `where` clause, rendered after the signature when the
    /// index's style keeps bounds.
    bounds: Option<String>,
    /// For a struct, its public fields — the thing you need in order to
    /// construct or destructure it.
    fields: Option<String>,
    /// The first line of the item's doc comment.
    summary: Option<String>,
    /// The first sentence of the item's doc comment.
    sentence: Option<String>,
    /// For a method, the trait or `impl` block it comes from, e.g.
    /// `impl where M: Writable`.
    group: Option<String>,
    /// The rustdoc ids of the types a function's return type names.
    returns: Vec<String>,
    /// The cargo features the item needs, its module's and type's included.
    needs: Needs,
}

impl Item {
    /// The signature with its `where` clause, when it has one.
    fn full_signature(&self) -> Option<String> {
        match (&self.signature, &self.bounds) {
            (Some(sig), Some(bounds)) => Some(format!("{sig} where {bounds}")),
            (sig, _) => sig.clone(),
        }
    }

    /// Sort key: module, then free items before type sections, then by name.
    fn sort_key(&self) -> (&str, bool, &str, &str) {
        (
            &self.module,
            self.owner.is_some(),
            self.owner.as_deref().unwrap_or(""),
            &self.name,
        )
    }
}

/// Render the whole index, grouped by module.
///
/// `docs` are the rustdoc JSON of the packages the crate is made of. The ids in one mean
/// nothing in another, so each is read by itself. `load` reads their source files.
fn render(
    docs: &[Value],
    load: Load<'_>,
    package: &str,
    root: &str,
    always: &[&str],
    style: Style,
) -> eyre::Result<String> {
    let mut items = Vec::new();
    let mut unnamed = Vec::new();
    let mut in_preludes: BTreeMap<String, Prelude> = BTreeMap::new();
    for doc in docs {
        let index = doc
            .get("index")
            .and_then(Value::as_object)
            .ok_or_else(|| eyre::eyre!("rustdoc JSON has no `index` map"))?;

        let names = Names::resolve(doc, always)?;
        let mut found = top_level_items(index, &names, always);
        found.extend(trait_methods(index, &names, always));
        let modules = Modules::of(doc, load, always)?;
        let (methods, nameless) = inherent_methods(index, &names, &modules, always);
        found.extend(methods);
        // Only the ones something in the index hands out.
        let returned: std::collections::HashSet<&String> =
            found.iter().flat_map(|i| &i.returns).collect();
        unnamed.extend(
            nameless
                .into_iter()
                .filter(|(id, _)| returned.contains(id))
                .map(|(_, item)| item),
        );
        items.extend(found);
        for (path, members) in preludes(index, &names, always) {
            let prelude = in_preludes.entry(path).or_default();
            for (name, needs) in members {
                prelude
                    .entry(name)
                    .and_modify(|n| *n = n.or(&needs))
                    .or_insert(needs);
            }
        }
    }
    unnamed.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));

    items.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    items.dedup_by(|a, b| a.sort_key() == b.sort_key() && a.full_signature() == b.full_signature());

    let grouped = grouped_owners(&items, style);
    if !grouped.is_empty() {
        // Within a grouped section, methods come after the type's other
        // members, one `impl` block at a time. The sort is stable, so names
        // stay alphabetical inside each block.
        items.sort_by(|a, b| {
            let rank = |i: &Item| {
                let key = (i.module.clone(), i.owner.clone().unwrap_or_default());
                if grouped.contains(&key) && i.kind == "fn" {
                    (1, i.group.clone().unwrap_or_default())
                } else {
                    (0, String::new())
                }
            };
            (
                &a.module,
                a.owner.is_some(),
                a.owner.as_deref().unwrap_or(""),
            )
                .cmp(&(
                    &b.module,
                    b.owner.is_some(),
                    b.owner.as_deref().unwrap_or(""),
                ))
                .then_with(|| rank(a).cmp(&rank(b)))
        });
    }

    Ok(emit(
        &items,
        &unnamed,
        &in_preludes,
        package,
        root,
        style,
        &grouped,
    ))
}

/// Structs, enums and their variants, traits, free functions and type aliases:
/// everything that has a path of its own.
fn top_level_items(
    index: &serde_json::Map<String, Value>,
    names: &Names,
    always: &[&str],
) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    for (id, detail) in index {
        let Some(name) = names.get(id).filter(|n| !skipped(&n.path())) else {
            continue;
        };
        items.push(item(name, detail, index));
        let variants = detail.pointer("/inner/enum/variants");
        for variant in variants.and_then(Value::as_array).into_iter().flatten() {
            let Some(detail) = variant.as_u64().and_then(|v| index.get(&v.to_string())) else {
                continue;
            };
            let Some(variant) = detail.get("name").and_then(Value::as_str) else {
                continue;
            };
            items.push(Item {
                owner: Some(name.name.clone()),
                ..item(
                    &Name {
                        name: variant.to_string(),
                        needs: name.needs.and(&Needs::of(detail, always)),
                        ..name.clone()
                    },
                    detail,
                    index,
                )
            });
        }
    }
    items
}

/// The entry for the item `detail`, listed as `name`.
fn item(name: &Name, detail: &Value, index: &serde_json::Map<String, Value>) -> Item {
    let kind = detail
        .get("inner")
        .and_then(Value::as_object)
        .and_then(|inner| inner.keys().next())
        .map_or("item", String::as_str);
    Item {
        kind: static_kind(kind),
        module: name.module.clone(),
        owner: None,
        name: name.name.clone(),
        signature: signature_of(detail),
        bounds: bounds_of(detail),
        fields: struct_fields(detail, index),
        summary: summary_of(detail),
        sentence: sentence_of(detail),
        group: None,
        returns: detail
            .pointer("/inner/function/sig/output")
            .map(named_types)
            .unwrap_or_default(),
        needs: name.needs.clone(),
    }
}

/// The rustdoc ids of every type `ty` names, at any depth.
fn named_types(ty: &Value) -> Vec<String> {
    let mut found: Vec<String> = type_id(Some(ty)).into_iter().collect();
    match ty {
        Value::Array(parts) => found.extend(parts.iter().flat_map(named_types)),
        Value::Object(parts) => found.extend(parts.values().flat_map(named_types)),
        _ => {}
    }
    found
}

/// The entry for the method `detail` of `owner`, or `None` when it is not a
/// function.
fn method(
    owner: &Name,
    section: &str,
    detail: &Value,
    index: &serde_json::Map<String, Value>,
    group: &str,
    needs: Needs,
) -> Option<Item> {
    detail.pointer("/inner/function")?;
    let name = Name {
        module: owner.module.clone(),
        name: detail.get("name")?.as_str()?.to_string(),
        needs,
    };
    Some(Item {
        owner: Some(section.to_string()),
        group: Some(group.to_string()),
        ..item(&name, detail, index)
    })
}

/// Trait methods. A trait rendered as a bare name teaches nothing: eval runs
/// invented query builders with the real trait method sitting undocumented
/// one line away, and `Job` listed no `perform_later`.
fn trait_methods(
    index: &serde_json::Map<String, Value>,
    names: &Names,
    always: &[&str],
) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    for (id, entry) in index {
        let Some(members) = entry
            .pointer("/inner/trait/items")
            .and_then(Value::as_array)
        else {
            continue;
        };
        let Some(name) = names.get(id).filter(|n| !skipped(&n.path())) else {
            continue;
        };
        for member in members {
            let Some(detail) = member.as_u64().and_then(|m| index.get(&m.to_string())) else {
                continue;
            };
            items.extend(method(
                name,
                &name.name,
                detail,
                index,
                &format!("trait {}", name.name),
                name.needs.and(&Needs::of(detail, always)),
            ));
        }
    }
    items
}

/// Associated functions and methods live inside `impl` blocks, which carry
/// no path of their own — attribute each back to the type it is `for`.
///
/// The second list holds the methods of types no path reaches, with the
/// type's id: a caller can hold such a value without being able to import its
/// type.
fn inherent_methods(
    index: &serde_json::Map<String, Value>,
    names: &Names,
    modules: &Modules,
    always: &[&str],
) -> (Vec<Item>, Vec<(String, Item)>) {
    let mut items: Vec<Item> = Vec::new();
    let mut unnamed: Vec<(String, Item)> = Vec::new();
    for entry in index.values() {
        let Some(imp) = entry.pointer("/inner/impl") else {
            continue;
        };
        // Trait impls restate the trait's own API; listing them triples the
        // file for no lookup value.
        if imp.get("trait").is_some_and(|t| !t.is_null()) {
            continue;
        }
        let Some(owner_id) = type_id(imp.get("for")).filter(|id| index.contains_key(id)) else {
            continue;
        };
        let mut section = imp.get("for").map(render_type).unwrap_or_default();
        let importable = names.get(&owner_id);
        if let Some(importable) = importable {
            // The impl can name the type by an alias of its own module.
            let generics = section.find('<').unwrap_or(section.len());
            section.replace_range(..generics, &importable.name);
        }
        if importable.is_some_and(|n| skipped(&n.path())) {
            continue;
        }
        let owner = importable.cloned().unwrap_or_else(|| Name {
            module: String::new(),
            name: section.clone(),
            needs: Needs::default(),
        });
        let group = imp
            .get("generics")
            .map(render_impl_bounds)
            .filter(|b| !b.is_empty())
            .map_or_else(|| "impl".to_string(), |b| format!("impl where {b}"));
        let needs = owner
            .needs
            .and(&modules.around(entry))
            .and(&Needs::of(entry, always));
        for member in imp
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(detail) = member.as_u64().and_then(|m| index.get(&m.to_string())) else {
                continue;
            };
            if detail.get("visibility").and_then(Value::as_str) != Some("public") {
                continue;
            }
            let needs = needs.and(&Needs::of(detail, always));
            let found = method(&owner, &section, detail, index, &group, needs);
            if importable.is_some() {
                items.extend(found);
            } else {
                unnamed.extend(found.map(|item| (owner_id.clone(), item)));
            }
        }
    }
    (items, unnamed)
}

/// Every `prelude` module and the names its glob import brings into scope.
///
/// Preludes are pure re-export modules, so they carry no items of their own and
/// would otherwise render as empty headings — yet `use loco_rs::prelude::*` is
/// the first line of essentially every file in a Loco app. Resolving the
/// re-exports is what tells a reader which names are *already* in scope.
///
/// Each name comes with the features it needs, the module's included.
fn preludes(
    index: &serde_json::Map<String, Value>,
    names: &Names,
    always: &[&str],
) -> Vec<(String, Vec<(String, Needs)>)> {
    names
        .modules
        .iter()
        .filter_map(|(path, module)| {
            if !path.ends_with("prelude") {
                return None;
            }
            let members = index
                .get(&module.id)?
                .pointer("/inner/module/items")?
                .as_array()?
                .iter()
                .filter_map(|m| index.get(&m.as_u64()?.to_string()))
                .filter(|m| m.get("visibility").and_then(Value::as_str) == Some("public"))
                .filter_map(|m| {
                    let import = m.pointer("/inner/use")?;
                    let name = import.get("name")?.as_str()?.to_string();
                    let target = import
                        .get("id")
                        .and_then(Value::as_u64)
                        .and_then(|id| index.get(&id.to_string()))
                        .map(|item| Needs::of(item, always))
                        .unwrap_or_default();
                    let needs = module.needs.and(&Needs::of(m, always)).and(&target);
                    Some((name, needs))
                })
                .collect::<Vec<_>>();
            if members.is_empty() {
                return None;
            }
            Some((path.clone(), members))
        })
        .collect()
}

/// The names a prelude brings into scope, with what each needs.
type Prelude = BTreeMap<String, Needs>;

/// A prelude's section: first the names it always brings, then the ones that
/// need a feature, one line for each set of features.
fn prelude_section(root: &str, path: &str, members: &Prelude) -> String {
    // What the whole prelude needs is said once, in its heading.
    let of_module = members
        .values()
        .cloned()
        .reduce(|a, b| a.shared(&b))
        .unwrap_or_default();
    let mut by_needs: BTreeMap<Needs, Vec<String>> = BTreeMap::new();
    for (name, needs) in members {
        by_needs
            .entry(needs.beyond(&of_module))
            .or_default()
            .push(format!("`{name}`"));
    }
    let mut out = format!(
        "\n## `{root}::{path}`{}\n\n\
         `use {root}::{path}::*;` brings these into scope. They are already \
         available — importing them again is redundant.\n",
        mark(&of_module, &Needs::default())
    );
    if let Some(always) = by_needs.remove(&Needs::default()) {
        let _ = write!(out, "\n{}\n", always.join(", "));
    }
    if !by_needs.is_empty() {
        out.push_str("\nThese only with the feature named after them:\n\n");
        for (needs, names) in &by_needs {
            let _ = writeln!(out, "- {} ({})", names.join(", "), needs.text());
        }
    }
    out
}

/// The note after a name that needs more than its section `said` it does.
fn mark(needs: &Needs, said: &Needs) -> String {
    let needs = needs.beyond(said);
    if needs.is_empty() {
        String::new()
    } else {
        format!(" ({})", needs.text())
    }
}

/// Format the collected items as grouped markdown.
/// The `(module, owner)` sections whose methods are listed grouped and bare.
fn grouped_owners(items: &[Item], style: Style) -> std::collections::HashSet<(String, String)> {
    let Some(limit) = style.group_methods_over else {
        return std::collections::HashSet::new();
    };
    let mut counts: std::collections::HashMap<(String, String), usize> =
        std::collections::HashMap::new();
    for item in items {
        if let (Some(owner), "fn") = (&item.owner, item.kind) {
            *counts
                .entry((item.module.clone(), owner.clone()))
                .or_default() += 1;
        }
    }
    counts
        .into_iter()
        .filter(|(_, n)| *n > limit)
        .map(|(key, _)| key)
        .collect()
}

#[allow(clippy::too_many_lines)]
fn emit(
    items: &[Item],
    unnamed: &[Item],
    preludes: &BTreeMap<String, Prelude>,
    package: &str,
    root: &str,
    style: Style,
    grouped: &std::collections::HashSet<(String, String)>,
) -> String {
    let title = if root.replace("::", "_") == package.replace('-', "_") {
        format!("`{package}`")
    } else {
        format!("`{package}` (as `{root}`)")
    };
    let mut out = format!(
        "# {title} public API index\n\n\
         Written from the rustdoc JSON of this version. Do not edit by hand.\n\n\
         Every symbol of `{package}` an app can import, grouped by module; module\n\
         headings are relative to `{root}`, and every heading plus name is a path that\n\
         compiles. If a symbol is not here, it does not exist — do not import it.\n\
         \"(needs feature ..)\" names the cargo feature of `loco-rs` that must be on in\n\
         `Cargo.toml` for that symbol, module or type; an entry without it needs {rest}.\n\
         Inherent methods and trait methods are listed under their type; trait\n\
         *implementations* are omitted, since they restate the trait's own API.\n",
        rest = if root.contains("::") {
            "only a\ndatabase driver (`sqlite` or `postgres`)"
        } else {
            "none"
        },
    );

    for (path, members) in preludes {
        out.push_str(&prelude_section(root, path, members));
    }

    // What a whole module or type needs is said once, in its heading.
    let mut shared: std::collections::HashMap<(&str, Option<&str>), Needs> =
        std::collections::HashMap::new();
    for item in items {
        for section in [None, item.owner.as_deref()] {
            shared
                .entry((&item.module, section))
                .and_modify(|needs| *needs = needs.shared(&item.needs))
                .or_insert_with(|| item.needs.clone());
        }
    }
    let nothing = Needs::default();

    let mut current_module: Option<&str> = None;
    let mut current_owner: Option<&str> = None;
    let mut current_group: Option<&str> = None;
    for item in items {
        let module = if item.module.is_empty() {
            root
        } else {
            &item.module
        };
        let of_module = &shared[&(item.module.as_str(), None)];
        let of_section = &shared[&(item.module.as_str(), item.owner.as_deref())];
        if current_module != Some(module) {
            let _ = write!(out, "\n## `{module}`{}\n", mark(of_module, &nothing));
            current_module = Some(module);
            current_owner = None;
        }
        if current_owner != item.owner.as_deref() {
            if let Some(owner) = &item.owner {
                let _ = write!(out, "\n\n### `{owner}`{}\n", mark(of_section, of_module));
            }
            current_owner = item.owner.as_deref();
            current_group = None;
        }
        let needs = mark(&item.needs, of_section);
        let signature = if style.where_clauses {
            item.full_signature()
        } else {
            item.signature.clone()
        };
        let bare = item.kind == "fn"
            && item
                .owner
                .as_ref()
                .is_some_and(|o| grouped.contains(&(item.module.clone(), o.clone())));
        if bare {
            if current_group != item.group.as_deref() {
                if let Some(group) = &item.group {
                    let _ = write!(out, "\n\n#### `{group}`\n");
                }
                current_group = item.group.as_deref();
            }
            let _ = write!(out, "\n- **{}**{needs}", item.name);
            if let Some(sig) = &signature {
                let _ = write!(out, "`{sig}`");
            }
            continue;
        }
        let _ = write!(out, "\n- `{}` **{}**{needs}", item.kind, item.name);
        if let Some(sig) = &signature {
            let _ = write!(out, "`{sig}`");
        }
        if let Some(fields) = &item.fields {
            let _ = write!(out, "` {fields}`");
        }
        let summary = if style.first_sentence {
            &item.sentence
        } else {
            &item.summary
        };
        if let Some(summary) = summary {
            let _ = write!(out, " — {summary}");
        }
    }
    out.push('\n');
    if !unnamed.is_empty() {
        out.push_str(
            "\n## Types with no path\n\n\
             Functions above return these. No path reaches them, so they cannot be\n\
             imported or written in a signature: call their methods on the returned value.\n",
        );
        let mut current: Option<&str> = None;
        for item in unnamed {
            if current != item.owner.as_deref() {
                current = item.owner.as_deref();
                let _ = write!(out, "\n### `{}`\n\n", current.unwrap_or_default());
            }
            let signature = item.signature.as_deref().unwrap_or_default();
            let _ = writeln!(
                out,
                "- **{}**{}`{signature}`",
                item.name,
                mark(&item.needs, &nothing)
            );
        }
    }
    out
}

/// `true` when a path is internal surface an app author never names.
fn skipped(path: &str) -> bool {
    SKIP_PREFIXES.iter().any(|p| path.starts_with(p)) || path.contains("::_")
}

/// rustdoc kind strings, narrowed to the ones we emit.
fn static_kind(kind: &str) -> &'static str {
    match kind {
        "struct" => "struct",
        "enum" => "enum",
        "trait" => "trait",
        "function" => "fn",
        "static" => "static",
        "macro" => "macro",
        "variant" => "variant",
        "struct_field" => "field",
        // Free and associated forms collapse to one label — a reader of the
        // index does not care which rustdoc called it.
        "type_alias" | "assoc_type" => "type",
        "constant" | "assoc_const" => "const",
        _ => "item",
    }
}

/// `["loco_rs", "controller", "format"]` → `controller::format`.
///
/// The crate name is dropped: every path in this file is `loco_rs`-rooted, and
/// repeating it 850 times buys nothing.
fn join_path(entry: &Value) -> String {
    entry
        .get("path")
        .and_then(Value::as_array)
        .map(|segments| {
            segments
                .iter()
                .filter_map(Value::as_str)
                .skip(1)
                .collect::<Vec<_>>()
                .join("::")
        })
        .unwrap_or_default()
}

/// A struct's public fields, rendered as `{ name: Type, ... }`.
///
/// Without these the index names a type but says nothing about constructing or
/// destructuring it. Two eval submissions invented `PageResponse.total_pages`
/// and `PageResponse.total_items`; the real shape is `{ page, meta }`, with the
/// counts living on `meta`. Nothing in the index contradicted them.
fn struct_fields(entry: &Value, index: &serde_json::Map<String, Value>) -> Option<String> {
    let ids = entry
        .pointer("/inner/struct/kind/plain/fields")?
        .as_array()?;
    let rendered = ids
        .iter()
        .filter_map(|id| {
            let field = index.get(&id.as_u64()?.to_string())?;
            if field.get("visibility").and_then(Value::as_str) != Some("public") {
                return None;
            }
            let name = field.get("name")?.as_str()?;
            let ty = render_type(field.pointer("/inner/struct_field")?);
            Some(format!("{name}: {ty}"))
        })
        .collect::<Vec<_>>();
    (!rendered.is_empty()).then(|| format!("{{ {} }}", rendered.join(", ")))
}

/// First sentence of an item's doc comment, if it has one.
fn summary_of(entry: &Value) -> Option<String> {
    let docs = entry.get("docs").and_then(Value::as_str)?;
    let first = docs.lines().find(|l| !l.trim().is_empty())?.trim();
    if first.is_empty() {
        return None;
    }
    Some(unlink(first.trim_end_matches('.')))
}

/// First sentence of an item's doc comment, if it has one.
///
/// The first paragraph is joined before cutting, so a sentence that wraps
/// across lines is kept whole rather than ending mid-phrase.
fn sentence_of(entry: &Value) -> Option<String> {
    let docs = entry.get("docs").and_then(Value::as_str)?;
    let paragraph = docs
        .lines()
        .map(str::trim)
        .skip_while(|l| l.is_empty())
        .take_while(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("```"))
        .collect::<Vec<_>>()
        .join(" ");
    let sentence = first_sentence(&paragraph).trim_end_matches('.').trim();
    (!sentence.is_empty()).then(|| clip(&unlink(sentence), SENTENCE_CAP))
}

/// Replace a rustdoc intra-doc link, `[text](Self::add)`, with its text: the
/// target is a Rust path, which resolves to nothing in a Markdown file. URLs,
/// anchors and file paths are kept.
fn unlink(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(mid) = rest.find("](") {
        let (head, tail) = rest.split_at(mid);
        let target = tail[2..].split_once(')').map(|(target, _)| target);
        match (head.rfind('['), target) {
            (Some(open), Some(target)) if !target.starts_with('#') && !target.contains('/') => {
                out.push_str(&head[..open]);
                out.push_str(&head[open + 1..]);
                rest = &tail[target.len() + 3..];
            }
            _ => {
                out.push_str(head);
                out.push_str("](");
                rest = &tail[2..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The longest summary the compact style keeps, in characters. A first
/// sentence is usually far shorter (median ~70); the long tail is prose about
/// *why*, which a lookup does not need.
const SENTENCE_CAP: usize = 100;

/// Cut `text` to at most `cap` characters at a word boundary, marking the cut.
fn clip(text: &str, cap: usize) -> String {
    if text.chars().count() <= cap {
        return text.to_string();
    }
    let end = text.char_indices().nth(cap).map_or(text.len(), |(i, _)| i);
    let mut cut = text[..end].rfind(' ').unwrap_or(end);
    // Never leave a code span open: it would swallow the rest of the line.
    if text[..cut].matches('`').count() % 2 == 1 {
        cut = text[..cut].rfind('`').unwrap_or(cut);
    }
    format!("{}…", text[..cut].trim_end_matches([',', ';', ':', ' ']))
}

/// Cut text at the end of its first sentence: a `.`, `!` or `?` followed by
/// whitespace, outside backticks and not ending a common abbreviation.
fn first_sentence(text: &str) -> &str {
    const ABBREVIATIONS: &[&str] = &["e.g", "i.e", "etc", "vs", "cf", "approx"];
    let mut in_code = false;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '`' => in_code = !in_code,
            '.' | '!' | '?' if !in_code => {
                let followed_by_space = chars.peek().is_some_and(|(_, n)| n.is_whitespace());
                let word = text[..at].rsplit(char::is_whitespace).next().unwrap_or("");
                let word = word.trim_start_matches(|ch: char| !ch.is_alphanumeric());
                if followed_by_space && !ABBREVIATIONS.contains(&word.to_lowercase().as_str()) {
                    return &text[..=at];
                }
            }
            _ => {}
        }
    }
    text
}

/// Reconstruct a callable's parameter list and return type.
fn signature_of(entry: &Value) -> Option<String> {
    let sig = entry.pointer("/inner/function/sig")?;
    let inputs = sig
        .get("inputs")
        .and_then(Value::as_array)
        .map(|args| {
            args.iter()
                .filter_map(|arg| {
                    let pair = arg.as_array()?;
                    let name = pair.first()?.as_str()?;
                    let ty = render_type(pair.get(1)?);
                    Some(if name == "self" && ty == "self" {
                        "self".to_string()
                    } else {
                        format!("{name}: {ty}")
                    })
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();

    let output = sig
        .get("output")
        .filter(|o| !o.is_null())
        .map(render_type)
        .map_or(String::new(), |t| format!(" -> {t}"));

    Some(format!("({inputs}){output}"))
}

/// A callable's `where` clause, without the keyword.
///
/// Without the where-clause a generic parameter is just a bare letter. Two
/// independent eval submissions failed to compile against
/// `Cache::get_or_insert_with_expiry` because `f: F` said nothing about F
/// being a Future with a particular Output — the one fact needed to call it.
fn bounds_of(entry: &Value) -> Option<String> {
    entry
        .pointer("/inner/function/generics")
        .map(render_where)
        .filter(|w| !w.is_empty())
}

/// An `impl` block's bounds — inline (`impl<M: Model>`) and `where` alike —
/// as one list, e.g. `M: Writable, S: Selection`. This is what tells a reader
/// in which states of a typestate builder a method can be called.
fn render_impl_bounds(generics: &Value) -> String {
    let inline = generics
        .get("params")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|param| {
            let name = param.get("name")?.as_str()?;
            let traits = param
                .pointer("/kind/type/bounds")?
                .as_array()?
                .iter()
                .filter_map(render_trait_bound)
                .collect::<Vec<_>>();
            (!traits.is_empty()).then(|| format!("{name}: {}", traits.join(" + ")))
        });
    let clause = render_where(generics);
    inline
        .chain((!clause.is_empty()).then_some(clause))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Render a `where` clause from a rustdoc `generics` block.
fn render_where(generics: &Value) -> String {
    let predicates = generics
        .get("where_predicates")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();

    predicates
        .iter()
        .filter_map(|predicate| {
            let bound = predicate.get("bound_predicate")?;
            let subject = bound.get("type").map(render_type)?;
            let traits = bound
                .get("bounds")
                .and_then(Value::as_array)?
                .iter()
                .filter_map(render_trait_bound)
                .collect::<Vec<_>>();
            (!traits.is_empty()).then(|| format!("{subject}: {}", traits.join(" + ")))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// One trait bound, including its generic arguments and associated types.
fn render_trait_bound(bound: &Value) -> Option<String> {
    let path = bound.pointer("/trait_bound/trait")?;
    let name = path
        .get("path")
        .and_then(Value::as_str)?
        .rsplit("::")
        .next()
        .unwrap_or_default()
        .to_string();

    let angle = path.pointer("/args/angle_bracketed");
    let args = angle
        .and_then(|a| a.get("args"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|a| a.get("type").map(render_type))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    // `Future<Output = X>` lives in `constraints`, not `args` — and Output is
    // the entire point of naming the bound.
    let constraints = angle
        .and_then(|a| a.get("constraints"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|c| {
                    let name = c.get("name")?.as_str()?;
                    let ty = c.pointer("/binding/equality/type").map(render_type)?;
                    Some(format!("{name} = {ty}"))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let all = [args, constraints].concat();
    Some(if all.is_empty() {
        name
    } else {
        format!("{name}<{}>", all.join(", "))
    })
}

/// The `id` a type resolves to, when it is a named path.
fn type_id(ty: Option<&Value>) -> Option<String> {
    ty?.pointer("/resolved_path/id")
        .and_then(Value::as_u64)
        .map(|id| id.to_string())
}

/// Render a rustdoc `Type` back into something that reads like Rust source.
///
/// Full fidelity is not the goal — this is a lookup aid, so generic arguments
/// are rendered but lifetimes and where-clauses are dropped for legibility.
fn render_type(ty: &Value) -> String {
    if let Some(p) = ty.get("primitive").and_then(Value::as_str) {
        return p.to_string();
    }
    if let Some(g) = ty.get("generic").and_then(Value::as_str) {
        return g.to_string();
    }
    if let Some(path) = ty.get("resolved_path") {
        let name = path
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .rsplit("::")
            .next()
            .unwrap_or("?");
        let args = path
            .pointer("/args/angle_bracketed/args")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|a| a.get("type").map(render_type))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        return if args.is_empty() {
            name.to_string()
        } else {
            format!("{name}<{}>", args.join(", "))
        };
    }
    if let Some(r) = ty.get("borrowed_ref") {
        let inner = r.get("type").map_or_else(|| "?".to_string(), render_type);
        let mutable = r
            .get("is_mutable")
            .and_then(Value::as_bool)
            .unwrap_or_default();
        return if mutable {
            format!("&mut {inner}")
        } else {
            format!("&{inner}")
        };
    }
    if let Some(items) = ty.get("tuple").and_then(Value::as_array) {
        if items.is_empty() {
            return "()".to_string();
        }
        let rendered = items.iter().map(render_type).collect::<Vec<_>>();
        return format!("({})", rendered.join(", "));
    }
    if let Some(inner) = ty.get("slice") {
        return format!("[{}]", render_type(inner));
    }
    if let Some(arr) = ty.get("array") {
        let inner = arr.get("type").map_or_else(|| "?".to_string(), render_type);
        let len = arr.get("len").and_then(Value::as_str).unwrap_or("_");
        return format!("[{inner}; {len}]");
    }
    if ty.get("impl_trait").is_some() {
        return "impl Trait".to_string();
    }
    if let Some(d) = ty.pointer("/dyn_trait/traits") {
        let names = d
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|t| {
                        t.pointer("/trait/path")
                            .and_then(Value::as_str)
                            .map(|p| p.rsplit("::").next().unwrap_or(p).to_string())
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        return format!("dyn {}", names.join(" + "));
    }
    if let Some(q) = ty.get("qualified_path") {
        let name = q.get("name").and_then(Value::as_str).unwrap_or("?");
        let base = q
            .get("self_type")
            .map_or_else(|| "?".to_string(), render_type);
        return format!("{base}::{name}");
    }
    if ty.get("infer").is_some() {
        return "_".to_string();
    }
    if let Some(ptr) = ty.get("raw_pointer") {
        let inner = ptr.get("type").map_or_else(|| "?".to_string(), render_type);
        return format!("*{inner}");
    }
    // `self` in a method signature arrives as a bare string.
    ty.as_str().unwrap_or("_").to_string()
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::{clip, first_sentence, render, unlink, Style};

    /// The `attrs` of an item under `#[cfg(feature = "..")]`.
    fn on(feature: &str) -> Value {
        json!([{"other": format!(
            "#[attr = CfgTrace([NameValue {{ name: \"feature\", value: Some(\"{feature}\"), span: a.rs:1:1 }}])]"
        )}])
    }

    /// A rustdoc entry written in `a.rs` on `lines`.
    fn entry(name: &str, visibility: &str, attrs: Value, lines: [u64; 2], inner: Value) -> Value {
        json!({
            "name": name,
            "visibility": visibility,
            "attrs": attrs,
            "span": {"filename": "a.rs", "begin": [lines[0], 1], "end": [lines[1], 2]},
            "inner": inner,
        })
    }

    #[test]
    fn a_feature_is_named_where_it_differs_from_the_parents() {
        let method = json!({"function": {"sig": {"inputs": [], "output": null}}});
        let block = |items: &[u64]| {
            json!({"impl": {
                "trait": null,
                "for": {"resolved_path": {"path": "Guard", "id": 2}},
                "items": items,
            }})
        };
        let import =
            |name: &str, id: u64| json!({"use": {"id": id, "name": name, "is_glob": false}});
        let module = |items: &[u64]| json!({"module": {"items": items}});
        let free = || json!([]);
        let doc = json!({
            "root": 0,
            "index": {
                "0": entry("krate", "public", free(), [1, 8], module(&[1, 2])),
                "1": entry("prelude", "public", free(), [1, 1], module(&[20, 21, 22])),
                "2": entry("Guard", "public", free(), [2, 2], json!({"struct": {}})),
                "4": entry("", "default", free(), [4, 4], block(&[6, 7])),
                "5": entry("", "default", free(), [7, 7], block(&[8])),
                "6": entry("plain", "public", free(), [4, 4], method.clone()),
                "7": entry("gated", "public", on("redis"), [4, 4], method.clone()),
                "8": entry("enclosed", "public", free(), [7, 7], method),
                "20": entry("", "public", free(), [1, 1], import("Guard", 2)),
                "21": entry("", "public", on("oauth"), [1, 1], import("SignIn", 90)),
                "22": entry("", "crate", free(), [1, 1], import("Private", 91)),
            },
            "paths": {"2": {"path": ["krate", "Guard"]}},
        });
        let source = "pub mod prelude {}\n\
             pub struct Guard;\n\
             \n\
             impl Guard { /* plain, gated */ }\n\
             #[cfg(feature = \"oauth\")]\n\
             mod client {\n\
                 impl Guard { /* enclosed */ }\n\
             }\n";
        let load = |_: &std::path::Path| Ok(source.to_string());
        let index = render(&[doc], &load, "krate", "krate", &[], Style::FULL).unwrap();
        for line in [
            "`Guard`",
            "- `SignIn` (needs feature `oauth`)",
            "- `fn` **plain**`()`",
            "- `fn` **gated** (needs feature `redis`)`()`",
            "- `fn` **enclosed** (needs feature `oauth`)`()`",
        ] {
            assert!(index.lines().any(|l| l == line), "no {line} in:\n{index}");
        }
        assert!(!index.contains("Private"));
    }

    #[test]
    fn first_sentence_skips_abbreviations_and_code() {
        assert_eq!(
            first_sentence("Find rows, e.g. by id. Then more."),
            "Find rows, e.g. by id."
        );
        assert_eq!(
            first_sentence("Calls `a.b()` on it. More."),
            "Calls `a.b()` on it."
        );
        assert_eq!(first_sentence("No terminator"), "No terminator");
    }

    #[test]
    fn clip_cuts_at_a_word_and_closes_no_code_span() {
        assert_eq!(clip("short", 10), "short");
        assert_eq!(clip("one two three four", 10), "one two…");
        assert_eq!(clip("see `long_name here` too", 12), "see…");
    }

    #[test]
    fn unlink_keeps_the_text_of_rust_paths_only() {
        assert_eq!(
            unlink("Like [`add`](Self::add), see [docs](https://loco.rs)."),
            "Like `add`, see [docs](https://loco.rs)."
        );
    }
}
