//! The names of the `#[encrypts]` columns in the application's source, for the log filter.
//!
//! A model reaches the running program only when something calls it, so nothing at run time can
//! list the encrypted columns before the first request. `migrations!` is expanded once in every
//! application, and every time the crate is compiled, so it reads them from the source: this
//! crate's `src/`, and that of each dependency given by `path`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::str::FromStr as _;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// The field types that encrypt without the attribute.
const TYPES: [&str; 5] = [
    "Encrypted",
    "EncryptedBytes",
    "EncryptedDocument",
    "EncryptedJson",
    "EncryptedSerialized",
];

/// The encrypted columns of the crate being compiled.
pub fn of_application() -> BTreeSet<String> {
    let mut found = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(|root| of_crate(Path::new(&root)))
        .unwrap_or_default();
    // An integration test with models of its own keeps them beside the call, not in `src/`.
    // A unit test runs outside the compiler, where a span has no file.
    if proc_macro::is_available()
        && let Some(file) = proc_macro::Span::call_site().local_file()
        && !file.components().any(|c| c.as_os_str() == "src")
        && let Some(directory) = file.parent()
    {
        of_directory(directory, &mut found);
    }
    found
}

/// The encrypted columns of the crate at `root` and of its `path` dependencies.
fn of_crate(root: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut waiting = vec![root.to_path_buf()];
    let mut seen = BTreeSet::new();
    while let Some(root) = waiting.pop() {
        let root = root.canonicalize().unwrap_or(root);
        if !seen.insert(root.clone()) {
            continue;
        }
        of_directory(&root.join("src"), &mut found);
        waiting.extend(path_dependencies(&root));
    }
    found
}

fn of_directory(directory: &Path, found: &mut BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            of_directory(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs")
            && let Ok(source) = std::fs::read_to_string(&path)
        {
            of_source(&source, found);
        }
    }
}

/// The encrypted fields of the structs in `source`. A file that is not Rust has none: the
/// compiler reports it when it is part of the crate.
fn of_source(source: &str, found: &mut BTreeSet<String>) {
    // Most files name neither, and are not worth a lexer.
    if !source.contains("encrypts") && !source.contains("Encrypted") {
        return;
    }
    if let Ok(tokens) = TokenStream::from_str(source) {
        of_items(tokens, found);
    }
}

fn of_items(tokens: TokenStream, found: &mut BTreeSet<String>) {
    let mut in_struct = false;
    for token in tokens {
        match token {
            TokenTree::Ident(ident) if ident == "struct" => in_struct = true,
            TokenTree::Punct(punct) if punct.as_char() == ';' => in_struct = false,
            TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => {
                if std::mem::take(&mut in_struct) {
                    of_fields(group.stream(), found);
                } else {
                    of_items(group.stream(), found);
                }
            }
            _ => {}
        }
    }
}

fn of_fields(tokens: TokenStream, found: &mut BTreeSet<String>) {
    let mut name = None;
    let mut encrypted = false;
    let mut in_type = false;
    let mut depth = 0_usize;
    for token in tokens {
        match token {
            TokenTree::Punct(punct) => match punct.as_char() {
                '<' => depth += 1,
                '>' => depth = depth.saturating_sub(1),
                ':' => in_type = true,
                ',' if depth == 0 => {
                    if encrypted {
                        found.extend(name.take());
                    }
                    (name, encrypted, in_type) = (None, false, false);
                }
                _ => {}
            },
            TokenTree::Ident(ident) => {
                let ident = ident.to_string();
                if in_type {
                    encrypted |= TYPES.contains(&ident.as_str());
                } else {
                    // The last word before the colon: `pub` comes first.
                    name = Some(ident.trim_start_matches("r#").to_owned());
                }
            }
            TokenTree::Group(group) if group.delimiter() == Delimiter::Bracket && !in_type => {
                encrypted |= matches!(
                    group.stream().into_iter().next(),
                    Some(TokenTree::Ident(ident)) if ident == "encrypts"
                );
            }
            _ => {}
        }
    }
    if encrypted {
        found.extend(name);
    }
}

/// The directories of the dependencies `root`'s manifest gives by `path`, itself or through
/// `workspace = true`. Loco's own crates have no model of the application.
fn path_dependencies(root: &Path) -> Vec<PathBuf> {
    let Ok(manifest) = std::fs::read_to_string(root.join("Cargo.toml")) else {
        return Vec::new();
    };
    let mut workspace = None;
    dependencies(&manifest, "")
        .into_iter()
        .filter(|dependency| !is_loco(&dependency.name))
        .filter_map(|dependency| {
            if let Some(path) = dependency.path {
                return Some(root.join(path));
            }
            if !dependency.workspace {
                return None;
            }
            let (directory, shared) = workspace
                .get_or_insert_with(|| workspace_of(root))
                .as_ref()?;
            let shared = shared.iter().find(|d| d.name == dependency.name)?;
            Some(directory.join(shared.path.as_ref()?))
        })
        .collect()
}

fn is_loco(name: &str) -> bool {
    name == "loco-rs" || name.starts_with("loco-orm") || name.starts_with("loco_orm")
}

/// The workspace `root` belongs to: its directory and the dependencies it shares.
fn workspace_of(root: &Path) -> Option<(PathBuf, Vec<Dependency>)> {
    root.ancestors().find_map(|directory| {
        let manifest = std::fs::read_to_string(directory.join("Cargo.toml")).ok()?;
        manifest
            .lines()
            .any(|line| line.trim().starts_with("[workspace"))
            .then(|| {
                (
                    directory.to_path_buf(),
                    dependencies(&manifest, "workspace."),
                )
            })
    })
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Dependency {
    name: String,
    path: Option<String>,
    workspace: bool,
}

/// The dependencies in the tables named `<prefix>dependencies` of `manifest` (a target's too):
/// enough of TOML for `name = { path = ".." }`, `name.workspace = true` and
/// `[dependencies.name]`.
fn dependencies(manifest: &str, prefix: &str) -> Vec<Dependency> {
    let table = format!("{prefix}dependencies");
    let mut found: Vec<Dependency> = Vec::new();
    // `None` outside the tables, `Some("")` in the table itself, else the dependency's name.
    let mut section: Option<String> = None;
    for line in manifest.lines() {
        let line = line.trim();
        if let Some(header) = line.strip_prefix('[') {
            let header = header.split(']').next().unwrap_or_default().trim();
            let own = |at: usize| at == 0 || (prefix.is_empty() && header.starts_with("target."));
            section = header.rfind(&table).filter(|at| own(*at)).and_then(|at| {
                match &header[at + table.len()..] {
                    "" => Some(String::new()),
                    rest => rest.strip_prefix('.').map(unquoted),
                }
            });
            continue;
        }
        let (Some(section), Some((key, value))) = (&section, line.split_once('=')) else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        let (name, field) = if section.is_empty() {
            key.split_once('.').unwrap_or((key, ""))
        } else {
            (section.as_str(), key)
        };
        let name = unquoted(name);
        let at = found
            .iter()
            .position(|d| d.name == name)
            .unwrap_or_else(|| {
                found.push(Dependency {
                    name,
                    ..Dependency::default()
                });
                found.len() - 1
            });
        let dependency = &mut found[at];
        match field.trim() {
            "path" => dependency.path = Some(unquoted(value)),
            "workspace" => dependency.workspace = value.starts_with("true"),
            "" => {
                dependency.path = inline(value, "path").map(unquoted);
                dependency.workspace =
                    inline(value, "workspace").is_some_and(|v| v.starts_with("true"));
            }
            _ => {}
        }
    }
    found
}

/// What follows `key =` in the inline table `value`.
fn inline<'a>(value: &'a str, key: &str) -> Option<&'a str> {
    value.strip_prefix('{')?.split([',', '}']).find_map(|part| {
        let (name, value) = part.split_once('=')?;
        (name.trim() == key).then(|| value.trim())
    })
}

/// `"text"` or `'text'`, with or without a comment after it, as `text`.
fn unquoted(text: &str) -> String {
    let text = text.trim();
    match text.chars().next() {
        Some(quote @ ('"' | '\'')) => text[1..].split(quote).next().unwrap_or_default().to_owned(),
        _ => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(source: &str) -> Vec<String> {
        let mut found = BTreeSet::new();
        of_source(source, &mut found);
        found.into_iter().collect()
    }

    #[test]
    fn finds_the_encrypted_fields_of_every_struct() {
        let source = r##"
            //! `#[encrypts] commented: String` in a doc comment is not a field.
            #[model]
            pub struct Account {
                pub id: i64,
                /// The diagnosis.
                #[encrypts]
                pub diagnosis: Option<String>,
                #[encrypts(deterministic, downcase)]
                #[validate(length(max = 20))]
                pub(crate) phone: String,
                pub plain: Option<String>,
                pub scan: Option<loco_rs::orm::EncryptedBytes<Mine>>,
                pub pairs: HashMap<String, String>,
                #[encrypts] pub r#type: String
            }
            mod inner {
                #[model]
                struct Nested<'a> { #[encrypts] nested: String, other: &'a str }
            }
            fn text() -> &'static str { "struct A { #[encrypts] quoted: String }" }
            struct Unit;
            fn later() { let encrypts = Encrypted { made: 1 }; }
        "##;
        assert_eq!(
            names(source),
            ["diagnosis", "nested", "phone", "scan", "type"]
        );
    }

    #[test]
    fn reads_the_path_dependencies_of_a_manifest() {
        let manifest = r#"
[package]
name = "app"
[dependencies]
serde = "1"
models = { version = "0.1", path = "../models" } # ours
"shared" = { workspace = true, features = ["a"] }
dotted.workspace = true
[dependencies.billing]
path = '../billing'
[target.'cfg(unix)'.dependencies]
unix = { path = "unix" }
[dev-dependencies]
fixtures = { path = "fixtures" }
[workspace.dependencies]
shared = { path = "shared" }
"#;
        let paths = |found: &[Dependency]| -> Vec<(String, Option<String>)> {
            found
                .iter()
                .filter(|d| d.path.is_some() || d.workspace)
                .map(|d| (d.name.clone(), d.path.clone()))
                .collect()
        };
        assert_eq!(
            paths(&dependencies(manifest, "")),
            [
                ("models".to_owned(), Some("../models".to_owned())),
                ("shared".to_owned(), None),
                ("dotted".to_owned(), None),
                ("billing".to_owned(), Some("../billing".to_owned())),
                ("unix".to_owned(), Some("unix".to_owned())),
            ]
        );
        assert_eq!(
            paths(&dependencies(manifest, "workspace.")),
            [("shared".to_owned(), Some("shared".to_owned()))]
        );
    }

    #[test]
    fn follows_the_path_dependencies_of_a_crate() {
        let root = std::env::temp_dir().join(format!("encrypted-columns-{}", std::process::id()));
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\"]\n[workspace.dependencies]\nshared = { path = \"shared\" }\n",
        );
        write(
            "app/Cargo.toml",
            "[dependencies]\nshared.workspace = true\nmodels = { path = \"../models\" }\nloco-rs = { path = \"../loco\" }\n",
        );
        write(
            "app/src/models/user.rs",
            "struct User { #[encrypts] in_app: String }",
        );
        // Dependencies that name each other are read once.
        write(
            "models/Cargo.toml",
            "[dependencies]\napp = { path = \"../app\" }\n",
        );
        write(
            "models/src/lib.rs",
            "struct A { #[encrypts] in_models: String }",
        );
        write("shared/Cargo.toml", "");
        write(
            "shared/src/lib.rs",
            "struct B { #[encrypts] in_shared: String }",
        );
        write(
            "loco/src/lib.rs",
            "struct C { #[encrypts] in_loco: String }",
        );
        let found = of_crate(&root.join("app"));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            found.into_iter().collect::<Vec<_>>(),
            ["in_app", "in_models", "in_shared"]
        );
    }
}
