//! `cargo loco app update`, Rails' `app:update`: the app's files against what
//! `loco new` of this version would write for the same choices.

pub mod diff;
pub mod fix;
mod profile;
pub mod template;

use std::{collections::BTreeMap, fs, path::Path, process::Command};

pub use profile::detect;

use crate::{Error, Result};

/// The paths the framework owns: compared unless every file is asked for. The
/// rest of a generated app is the app's own code, as in Rails.
const OWNED_DIRS: &[&str] = &[
    "bin/", ".kamal/", "config/", ".cargo/", ".github/", ".claude/", ".agents/", "src/bin/",
];
const OWNED_FILES: &[&str] = &[
    "Dockerfile",
    ".dockerignore",
    ".gitignore",
    ".rustfmt.toml",
    "rust-analyzer.toml",
    ".env.example",
    "AGENTS.md",
];

/// The program an app's `src/bin/main.rs` runs in this version, which 1.x apps have not.
const MAIN: &str = "src/bin/main.rs";

/// Why [`plan`] leaves [`MAIN`] out: the new one calls `app::main`, and the app has no such
/// function, so taking it would leave an app that does not compile. `None` when it has.
#[must_use]
pub fn main_left_out(root: &Path) -> Option<String> {
    let app = fs::read_to_string(root.join("src/app.rs")).ok()?;
    let has_main = syn::parse_file(&app).map_or_else(
        |_| app.contains("fn main("),
        |file| {
            file.items
                .iter()
                .any(|item| matches!(item, syn::Item::Fn(f) if f.sig.ident == "main"))
        },
    );
    (!has_main).then(|| {
        format!(
            "{MAIN} is left as it is: the new one runs `app::main()`, which src/app.rs does not \
             have. To take it, add this to src/app.rs and run `cargo loco app update` again:\n\n    \
             pub fn main() -> loco_rs::cli::Main {{\n        \
             Box::pin(loco_rs::cli::main::<App>())\n    }}"
        )
    })
}

/// A template file as it would be written now, and what the app has.
#[derive(Debug, Clone)]
pub struct FileUpdate {
    /// Relative to the app's root, with `/` separators.
    pub path: String,
    /// `None` when the app has no such file.
    pub current: Option<Vec<u8>>,
    pub updated: Vec<u8>,
}

impl FileUpdate {
    #[must_use]
    pub fn identical(&self) -> bool {
        self.current.as_deref() == Some(self.updated.as_slice())
    }

    /// The unified diff, or a note for a file that is not text.
    #[must_use]
    pub fn diff(&self) -> String {
        let current = self.current.as_deref().unwrap_or_default();
        match (
            std::str::from_utf8(current),
            std::str::from_utf8(&self.updated),
        ) {
            (Ok(old), Ok(new)) => {
                let shown = diff::unified(old, new, &self.path);
                if shown.is_empty() && !self.identical() {
                    format!("{}: only the line endings differ\n", self.path)
                } else {
                    shown
                }
            }
            _ => format!("{}: binary files differ\n", self.path),
        }
    }

    /// The app's text with the differences in conflict markers; `None` for a
    /// file that is not text.
    #[must_use]
    pub fn merged(&self) -> Option<String> {
        let old = std::str::from_utf8(self.current.as_deref()?).ok()?;
        let new = std::str::from_utf8(&self.updated).ok()?;
        Some(like(old, &diff::conflict_markers(old, new)))
    }

    /// Writes the new content into the app.
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn write(&self, root: &Path) -> Result<()> {
        write(root, &self.path, &self.updated)
    }
}

/// `text` with the line endings of `like_this`.
fn like(like_this: &str, text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    if like_this.contains("\r\n") {
        text.replace('\n', "\r\n")
    } else {
        text
    }
}

/// Writes `content` at `path` of the app, creating its directory.
///
/// # Errors
///
/// When the file cannot be written.
pub fn write(root: &Path, path: &str, content: &[u8]) -> Result<()> {
    let target = root.join(path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&target, content)?;
    // As `loco new` leaves the scripts it writes.
    #[cfg(unix)]
    if path.starts_with("bin/") {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn owned(path: &str) -> bool {
    OWNED_FILES.contains(&path) || OWNED_DIRS.iter().any(|dir| path.starts_with(dir))
}

/// The version and name of a migration file: `m20250101_120000`, `create_users`.
fn migration(path: &str) -> Option<(&str, &str)> {
    let module = path.strip_prefix("src/migrations/")?.strip_suffix(".rs")?;
    let (version, name) = (module.get(..16)?, module.get(16..)?);
    let digits = version.bytes().enumerate().all(|(i, b)| match i {
        0 => b == b'm',
        9 => b == b'_',
        _ => b.is_ascii_digit(),
    });
    (digits && name.starts_with('_')).then_some((version, &name[1..]))
}

/// A generated migration is stamped with the time it was rendered. Give it the
/// name the app's own has, so the two are compared; `known` keeps one name per
/// migration across renderings.
#[doc(hidden)]
#[must_use]
pub fn settle_migrations(
    rendered: template::Rendered,
    root: &Path,
    known: &mut BTreeMap<String, String>,
) -> template::Rendered {
    let apps: Vec<String> = fs::read_dir(root.join("src/migrations"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| format!("src/migrations/{}", e.file_name().to_string_lossy()))
        .collect();
    let mut renames = Vec::new();
    for path in rendered.keys() {
        let Some((version, name)) = migration(path) else {
            continue;
        };
        let made = format!("{version}_{name}");
        let module = known.entry(name.to_string()).or_insert_with(|| {
            apps.iter()
                .filter_map(|p| migration(p))
                .find(|(_, other)| *other == name)
                .map_or_else(|| made.clone(), |(v, n)| format!("{v}_{n}"))
        });
        renames.push((made, module.clone()));
    }
    rendered
        .into_iter()
        .map(|(mut path, mut content)| {
            for (from, to) in &renames {
                path = path.replace(from, to);
                if let Ok(text) = std::str::from_utf8(&content)
                    && text.contains(from)
                {
                    content = text.replace(from, to).into_bytes();
                }
            }
            (path, content)
        })
        .collect()
}

/// Writes a rendering into a temporary directory.
fn lay_out(rendered: &template::Rendered) -> Result<tree_fs::Tree> {
    let out = tree_fs::TreeBuilder::default()
        .drop(true)
        .create()
        .map_err(|e| Error::Message(format!("cannot create a temporary directory: {e}")))?;
    template::write_all(rendered, &out.root)?;
    Ok(out)
}

/// The generated secrets differ on every render: a line that does is taken from
/// the app's line for the same setting, so a secret is never offered for change.
/// A setting the app does not have keeps the new one.
fn keep_secrets(first: &str, second: &str, current: &str) -> String {
    let own: BTreeMap<_, _> = settings_of(current)
        .into_iter()
        .zip(current.lines())
        .filter_map(|(setting, line)| Some((setting?, line)))
        .collect();
    let mut out = String::new();
    for ((line, again), setting) in first.lines().zip(second.lines()).zip(settings_of(first)) {
        let kept = setting
            .filter(|_| line != again)
            .and_then(|setting| own.get(&setting));
        out.push_str(kept.unwrap_or(&line));
        out.push('\n');
    }
    if !first.ends_with('\n') {
        out.pop();
    }
    out
}

/// The setting each line of a YAML file holds: the keys it is nested under and
/// its own, and which one of that name it is. `None` for any other line.
fn settings_of(text: &str) -> Vec<Option<(Vec<&str>, usize)>> {
    let mut open: Vec<(usize, &str)> = Vec::new();
    let mut seen: BTreeMap<Vec<&str>, usize> = BTreeMap::new();
    text.lines()
        .map(|line| {
            let indent = line.len() - line.trim_start().len();
            let key = key_of(line)?;
            open.retain(|(at, _)| *at < indent);
            open.push((indent, key));
            let path: Vec<&str> = open.iter().map(|(_, key)| *key).collect();
            let nth = seen.entry(path.clone()).or_insert(0);
            *nth += 1;
            Some((path, *nth))
        })
        .collect()
}

/// `secret` of `    secret: x`, `jwt` of `  jwt:`, `- name` of `  - name: x`.
fn key_of(line: &str) -> Option<&str> {
    let line = line.trim();
    let key = line
        .split_once(": ")
        .map(|(key, _)| key)
        .or_else(|| line.strip_suffix(':'))?;
    let name = key.strip_prefix("- ").unwrap_or(key);
    (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')).then_some(key)
}

/// `loco new` formats what it writes; do the same before comparing.
#[doc(hidden)]
pub fn format_rust(root: &Path, rendered: &Path, path: &str) {
    if Path::new(path).extension().is_some_and(|e| e == "rs") {
        let mut command = Command::new("rustfmt");
        command.args(["--edition", "2021"]);
        let config = root.join(".rustfmt.toml");
        if config.is_file() {
            command.arg("--config-path").arg(config);
        }
        // Without rustfmt the file is compared as rendered.
        command.arg(rendered).output().ok();
    }
}

/// The template files for the app at `root`, each with what the app has; with
/// `all`, the app's own code too.
///
/// # Errors
///
/// When `root` is not a Loco app or the templates cannot be rendered.
pub fn plan(root: &Path, all: bool, templates: &template::Templates) -> Result<Vec<FileUpdate>> {
    let settings = detect(root)?;
    let mut known = BTreeMap::new();
    let first = settle_migrations(template::render(templates, &settings)?, root, &mut known);
    let second = settle_migrations(template::render(templates, &settings)?, root, &mut known);
    let paths: Vec<String> = first.keys().cloned().collect();
    let (first, second) = (lay_out(&first)?, lay_out(&second)?);
    let mut files = Vec::new();
    let no_main = main_left_out(root).is_some();
    for path in paths {
        if no_main && path == MAIN {
            continue;
        }
        // The placeholder a fresh app has until its frontend is built, and the
        // description `cargo loco skills` writes from the app's own code.
        if path.starts_with("frontend/dist/")
            || path.ends_with("/skills/loco/app.md")
            || !(all || owned(&path))
        {
            continue;
        }
        let rendered = first.root.join(&path);
        format_rust(root, &rendered, &path);
        let mut updated = fs::read(&rendered)?;
        let current = fs::read(root.join(&path)).ok();
        if let Some(current) = &current {
            let other = second.root.join(&path);
            format_rust(root, &other, &path);
            let again = fs::read(&other)?;
            if again != updated
                && let (Ok(a), Ok(b), Ok(c)) = (
                    std::str::from_utf8(&updated),
                    std::str::from_utf8(&again),
                    std::str::from_utf8(current),
                )
            {
                updated = keep_secrets(a, b, c).into_bytes();
            }
            // A checkout with CRLF endings is not a change.
            if let (Ok(current), Ok(new)) =
                (std::str::from_utf8(current), std::str::from_utf8(&updated))
            {
                updated = like(current, new).into_bytes();
            }
        }
        files.push(FileUpdate {
            path,
            current,
            updated,
        });
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_stays_the_apps_own() {
        // The first `secret` is fixed, the second generated.
        let first = "auth:\n  secret: dev\n  secret: AAAA\n  expiration: 1\n";
        let second = "auth:\n  secret: dev\n  secret: BBBB\n  expiration: 1\n";
        let current = "auth:\n  secret: dev\n  secret: mine\n  expiration: 2\n";
        assert_eq!(
            keep_secrets(first, second, current),
            "auth:\n  secret: dev\n  secret: mine\n  expiration: 1\n"
        );
    }

    #[test]
    fn the_program_waits_for_an_app_with_a_main() {
        let left_out = |app: &str| {
            let tree = tree_fs::TreeBuilder::default()
                .drop(true)
                .add("src/app.rs", app)
                .create()
                .unwrap();
            main_left_out(&tree.root)
        };
        let why = left_out("pub struct App;\n// fn main()\n").unwrap();
        assert!(
            why.contains("pub fn main() -> loco_rs::cli::Main {"),
            "{why}"
        );
        assert_eq!(
            left_out("pub struct App;\npub fn main() -> cli::Main { todo!() }\n"),
            None
        );
    }

    #[test]
    fn a_secret_is_the_one_of_the_same_setting() {
        let render = |a: &str, b: &str| {
            format!(
                "auth:\n  # Signs the cookie.\n  session:\n    secret: {a}\n\n  jwt:\n    \
                 secret: {b}\n    expiration: 1\nkeys:\n  - name: one\n    secret: {a}\n"
            )
        };
        let (first, second) = (render("A1", "A2"), render("B1", "B2"));

        // No `session` yet: its secret is new, and `jwt` keeps its own.
        let current = "auth:\n  jwt:\n    secret: mine\n    expiration: 1\n";
        let kept = render("A1", "mine");
        assert_eq!(keep_secrets(&first, &second, current), kept);

        // In another order.
        let current = "auth:\n  jwt:\n    secret: j\n  session:\n    secret: s\n";
        let kept = keep_secrets(&first, &second, current);
        assert!(kept.contains("session:\n    secret: s\n"), "{kept}");
        assert!(kept.contains("jwt:\n    secret: j\n"), "{kept}");
        assert!(kept.contains("- name: one\n    secret: A1\n"), "{kept}");
    }
}
