//! Renders generator templates and writes them into an app.
//!
//! A template is YAML frontmatter, a `---` line, then the body. The whole
//! template is rendered with Tera first, then the frontmatter says where the
//! body goes (`to`), when to skip it, and which other files to inject into.
//!
//! This was the `rrgen` crate (<https://github.com/jondot/rrgen>, by Dotan Nahum, Apache-2.0), and
//! is changed from it. It lives here so generators render with the
//! same Tera 2 that `loco-rs` already builds; `rrgen` pulled in Tera 1 and
//! everything Tera 1 depends on, the largest single cost in an app's build.
/// Under `--json` the generator's progress lines must not reach stdout.
static TO_STDERR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn say_line(line: &str) {
    use std::io::Write as _;
    if TO_STDERR.load(std::sync::atomic::Ordering::Relaxed) {
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    } else {
        let _ = writeln!(std::io::stdout().lock(), "{line}");
    }
}

/// Sends the generator's progress lines to stderr instead of stdout.
pub fn set_stdout_to_stderr(on: bool) {
    TO_STDERR.store(on, std::sync::atomic::Ordering::Relaxed);
}

use std::path::{Path, PathBuf};

use crate::{
    files,
    inflect::Inflect,
    wiring::{self, Place},
};
use chrono::DateTime;
use heck::{ToKebabCase, ToLowerCamelCase, ToSnakeCase, ToTitleCase, ToUpperCamelCase};
use regex::Regex;
use serde::{Deserialize, Deserializer};
use tera::{Context, Kwargs, State, Tera, TeraResult};

#[derive(Deserialize, Debug, Default)]
struct FrontMatter {
    to: String,

    #[serde(default)]
    skip_exists: bool,

    #[serde(default)]
    skip_glob: Option<String>,

    #[serde(default)]
    message: Option<String>,

    #[serde(default)]
    injections: Option<Vec<Injection>>,
}

#[derive(Deserialize, Debug, Default)]
struct Injection {
    into: String,
    content: String,

    #[serde(default, deserialize_with = "regex")]
    skip_if: Option<Regex>,

    /// A place in a Rust file, found by parsing it.
    #[serde(default)]
    at: Option<Place>,

    #[serde(default, deserialize_with = "regex")]
    before: Option<Regex>,

    #[serde(default, deserialize_with = "regex")]
    before_last: Option<Regex>,

    #[serde(default, deserialize_with = "regex")]
    after: Option<Regex>,

    #[serde(default, deserialize_with = "regex")]
    after_last: Option<Regex>,

    #[serde(default, deserialize_with = "regex")]
    remove_lines: Option<Regex>,

    #[serde(default)]
    prepend: bool,

    #[serde(default)]
    append: bool,
}

fn regex<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Regex>, D::Error> {
    Option::<String>::deserialize(deserializer)?
        .map(|pattern| Regex::new(&pattern).map_err(serde::de::Error::custom))
        .transpose()
}

#[derive(thiserror::Error, Debug)]
#[non_exhaustive]
pub enum Error {
    #[error("{0}")]
    Message(String),

    #[error("cannot inject into `{path}`: file does not exist")]
    InjectionTargetMissing { path: String },

    #[error(
        "cannot inject into `{path}`: no line matches the `{strategy}` pattern `{pattern}`\n\n\
         Nothing was written, so this was not added:\n\n{content}\n\n\
         Restore a line matching that pattern in `{path}` and run this again, or \
         add the content by hand."
    )]
    InjectionAnchorNotFound {
        path: String,
        strategy: &'static str,
        pattern: String,
        content: String,
    },

    #[error(
        "cannot add to `{path}`: {reason}\n\nNothing was written, so this was not \
         added:\n\n{content}\n\nFix `{path}` and run this again."
    )]
    PlaceNotFound {
        path: String,
        reason: String,
        content: String,
    },

    #[error(
        "nothing was written: `{path}` would not parse as Rust with the generated code in \
         it ({reason}), at:\n\n    {line}"
    )]
    DoesNotParse {
        path: String,
        line: String,
        reason: String,
    },

    #[error(
        "cannot inject into `{path}`: the injection says where to write but not where to put it \
         — expected one of `at`, `before`, `before_last`, `after`, `after_last`, `prepend`, `append`, \
         or `remove_lines`"
    )]
    InjectionHasNoPlacement { path: String },

    #[error(transparent)]
    Tera(#[from] tera::Error),
    #[error(transparent)]
    IO(#[from] std::io::Error),
    #[error(transparent)]
    #[allow(clippy::upper_case_acronyms)]
    YAML(#[from] serde_yaml::Error),
    #[error(transparent)]
    Glob(#[from] glob::PatternError),
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum GenResult {
    Skipped,
    Generated { message: Option<String> },
}

fn apply_injection(injection: &Injection, file_content: &str) -> Result<Option<String>> {
    let content = &injection.content;

    let new_content = if injection.prepend {
        format!("{content}\n{file_content}")
    } else if injection.append {
        let sep = if file_content.is_empty() || file_content.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        format!("{file_content}{sep}{content}")
    } else if let Some(place) = &injection.at {
        wiring::add(file_content, place, content).map_err(|reason| Error::PlaceNotFound {
            path: injection.into.clone(),
            reason,
            content: indent(content),
        })?
    } else if let Some(before) = &injection.before {
        insert(injection, file_content, "before", |lines| {
            lines.iter().position(|ln| before.is_match(ln))
        })?
    } else if let Some(before_last) = &injection.before_last {
        insert(injection, file_content, "before_last", |lines| {
            lines.iter().rposition(|ln| before_last.is_match(ln))
        })?
    } else if let Some(after) = &injection.after {
        insert(injection, file_content, "after", |lines| {
            lines
                .iter()
                .position(|ln| after.is_match(ln))
                .map(|p| p + 1)
        })?
    } else if let Some(after_last) = &injection.after_last {
        insert(injection, file_content, "after_last", |lines| {
            lines
                .iter()
                .rposition(|ln| after_last.is_match(ln))
                .map(|p| p + 1)
        })?
    } else if let Some(remove_lines) = &injection.remove_lines {
        let kept = file_content
            .lines()
            .filter(|line| !remove_lines.is_match(line))
            .collect::<Vec<_>>();
        if kept.len() == file_content.lines().count() {
            return Ok(None);
        }
        kept.join("\n")
    } else {
        return Err(Error::InjectionHasNoPlacement {
            path: injection.into.clone(),
        });
    };

    Ok(Some(keep_trailing_newline(file_content, new_content)))
}

fn insert(
    injection: &Injection,
    file_content: &str,
    strategy: &'static str,
    locate: impl Fn(&[&str]) -> Option<usize>,
) -> Result<String> {
    let mut lines = file_content.lines().collect::<Vec<_>>();
    let pos = locate(&lines).ok_or_else(|| Error::InjectionAnchorNotFound {
        path: injection.into.clone(),
        strategy,
        pattern: injection.pattern(strategy),
        content: indent(&injection.content),
    })?;
    lines.insert(pos, &injection.content);
    Ok(lines.join("\n"))
}

fn keep_trailing_newline(original: &str, mut new: String) -> String {
    if original.ends_with('\n') && !new.ends_with('\n') {
        new.push('\n');
    }
    new
}

fn indent(content: &str) -> String {
    content
        .lines()
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

impl Injection {
    fn pattern(&self, strategy: &str) -> String {
        let pattern = match strategy {
            "before" => self.before.as_ref(),
            "before_last" => self.before_last.as_ref(),
            "after" => self.after.as_ref(),
            "after_last" => self.after_last.as_ref(),
            _ => None,
        };
        pattern.map_or_else(|| "<none>".to_string(), ToString::to_string)
    }
}

fn parse_template(input: &str) -> Result<(FrontMatter, String)> {
    // normalize line endings
    let input = input.replace("\r\n", "\n");

    let (fm, body) = input.split_once("---\n").ok_or_else(|| {
        Error::Message("cannot split document to frontmatter and body".to_string())
    })?;
    let frontmatter: FrontMatter = serde_yaml::from_str(fm)?;
    Ok((frontmatter, body.to_string()))
}

/// `{{ ts | date(format="%Y%m%d_%H%M%S") }}` on an RFC 3339 timestamp. Tera 1
/// had this built in; Tera 2 does not.
// `Kwargs` by value is Tera's `Filter` signature, not a choice.
#[allow(clippy::needless_pass_by_value)]
fn date(value: &str, kwargs: Kwargs, _: &State<'_>) -> TeraResult<String> {
    let format: String = kwargs
        .get("format")?
        .unwrap_or_else(|| "%Y-%m-%d".to_string());
    let ts = DateTime::parse_from_rfc3339(value).map_err(|err| {
        tera::Error::message(format!("`date` expects an RFC 3339 timestamp: {err}"))
    })?;
    Ok(ts.format(&format).to_string())
}

fn template_engine() -> Tera {
    let mut tera = Tera::default();
    tera.register_filter("pascal_case", |s: &str, _: Kwargs, _: &State<'_>| {
        s.to_upper_camel_case()
    });
    tera.register_filter("camel_case", |s: &str, _: Kwargs, _: &State<'_>| {
        s.to_lower_camel_case()
    });
    tera.register_filter("kebab_case", |s: &str, _: Kwargs, _: &State<'_>| {
        s.to_kebab_case()
    });
    tera.register_filter("lower_case", |s: &str, _: Kwargs, _: &State<'_>| {
        s.to_lowercase()
    });
    tera.register_filter("snake_case", |s: &str, _: Kwargs, _: &State<'_>| {
        s.to_snake_case()
    });
    tera.register_filter("title_case", |s: &str, _: Kwargs, _: &State<'_>| {
        s.to_title_case()
    });
    tera.register_filter("upper_case", |s: &str, _: Kwargs, _: &State<'_>| {
        s.to_uppercase()
    });
    tera.register_filter("plural", |s: &str, _: Kwargs, _: &State<'_>| s.to_plural());
    tera.register_filter("singular", |s: &str, _: Kwargs, _: &State<'_>| {
        s.to_singular()
    });
    tera.register_filter("date", date);
    tera
}

pub struct RRgen {
    working_dir: Option<PathBuf>,
    /// Do not print the files written.
    quiet: bool,
    template_engine: Tera,
}

impl Default for RRgen {
    fn default() -> Self {
        Self {
            working_dir: None,
            quiet: false,
            template_engine: template_engine(),
        }
    }
}

impl RRgen {
    #[must_use]
    pub fn with_working_dir<P: AsRef<Path>>(path: P) -> Self {
        Self {
            working_dir: Some(path.as_ref().to_path_buf()),
            ..Default::default()
        }
    }

    /// Writes files without printing their names.
    #[must_use]
    pub const fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    fn say(&self, what: &str, path: &Path) {
        if !self.quiet {
            files::say(format!("{what}: {}", path.display()));
        }
    }

    /// Renders `input` with `vars` and writes the result where its frontmatter
    /// says.
    ///
    /// # Errors
    ///
    /// When the template does not render or parse, an injection target or
    /// anchor is missing, or a file cannot be written.
    pub fn generate(&self, input: &str, vars: &serde_json::Value) -> Result<GenResult> {
        files::transaction(|| self.render(input, vars))
    }

    fn render(&self, input: &str, vars: &serde_json::Value) -> Result<GenResult> {
        let rendered =
            self.template_engine
                .render_str(input, &Context::from_serialize(vars)?, false)?;
        let (frontmatter, body) = parse_template(&rendered)?;

        let path_to = self.path(&frontmatter.to);

        if frontmatter.skip_exists && files::exists(&path_to) {
            self.say("skipped (exists)", &path_to);
            return Ok(GenResult::Skipped);
        }
        if let Some(skip_glob) = frontmatter.skip_glob {
            // Resolve against the working dir, like every other path in the
            // template. Globbing the process's current directory instead means
            // the skip silently never fires for a caller that set one.
            let skip_glob = self.working_dir.as_ref().map_or_else(
                || skip_glob.clone(),
                |dir| dir.join(&skip_glob).to_string_lossy().into_owned(),
            );
            if let Some(found) = glob::glob(&skip_glob)?.flatten().next() {
                self.say("skipped (exists)", &found);
                return Ok(GenResult::Skipped);
            }
        }

        if files::exists(&path_to) {
            self.say("overwritten", &path_to);
        } else {
            self.say("added", &path_to);
        }
        files::write(&path_to, body)?;
        for injection in frontmatter.injections.iter().flatten() {
            self.inject(injection)?;
        }

        Ok(GenResult::Generated {
            message: frontmatter.message.clone(),
        })
    }

    /// Whether `rel_path` (relative to the generation root) exists. Generators
    /// use it to inject into a file only when it is there, since an injection
    /// into a missing file is an error.
    #[must_use]
    pub fn exists(&self, rel_path: &str) -> bool {
        files::exists(&self.path(rel_path))
    }

    /// The text of `rel_path`, when the app has that file.
    #[must_use]
    pub fn read(&self, rel_path: &str) -> Option<String> {
        files::read_to_string(&self.path(rel_path)).ok()
    }

    fn path(&self, rel_path: &str) -> PathBuf {
        self.working_dir
            .as_ref()
            .map_or_else(|| PathBuf::from(rel_path), |dir| dir.join(rel_path))
    }

    fn inject(&self, injection: &Injection) -> Result<()> {
        let path = if injection.append {
            self.module_list(&injection.into)?
        } else {
            self.path(&injection.into)
        };
        if !files::exists(&path) {
            return Err(Error::InjectionTargetMissing {
                path: injection.into.clone(),
            });
        }
        let old = files::read_to_string(&path)?;
        if injection.append
            && declared_module(&injection.content).is_some_and(|name| wiring::declares(&old, name))
        {
            return Ok(());
        }
        if injection
            .skip_if
            .as_ref()
            .is_some_and(|skip_if| skip_if.is_match(&old))
        {
            return Ok(());
        }
        // `None`: a removal that matched nothing. The file is already in the
        // state the template asked for.
        if let Some(new) = apply_injection(injection, &old)? {
            files::write(&path, new)?;
            self.say("injected", &path);
        }
        Ok(())
    }

    /// [`Self::module_list`] for a folder in another one, such as
    /// `src/controllers/admin/mod.rs`: it is declared in the list of that one.
    fn nested_module_list(&self, root: &str, folders: &[&str], folder: &str) -> Result<PathBuf> {
        let parent = format!("{root}/{}", folders.join("/"));
        let list = format!("{parent}/{folder}/mod.rs");
        let other = format!("{parent}/{folder}.rs");
        let list = if !self.exists(&list) && self.exists(&other) {
            self.path(&other)
        } else {
            let list = self.path(&list);
            if !files::exists(&list) {
                files::write(&list, "")?;
            }
            list
        };
        let parent = self.module_list(&format!("{parent}/mod.rs"))?;
        self.declare(&parent, folder, &format!("pub mod {folder};"))?;
        Ok(list)
    }

    /// Adds `declaration`, of the module `name`, to the end of `list`.
    fn declare(&self, list: &Path, name: &str, declaration: &str) -> Result<()> {
        let declared = files::read_to_string(list)?;
        if !wiring::declares(&declared, name) {
            let sep = if declared.is_empty() || declared.ends_with('\n') {
                ""
            } else {
                "\n"
            };
            files::write(list, format!("{declared}{sep}{declaration}\n"))?;
            self.say("injected", list);
        }
        Ok(())
    }

    /// The file that declares the modules of a folder, for the `mod.rs` a
    /// template names: that file, `src/<folder>.rs`, or the `main.rs` of a test
    /// target of its own. A folder the app does not have yet is made, and
    /// declared in `src/lib.rs` or `tests/mod.rs`.
    fn module_list(&self, into: &str) -> Result<PathBuf> {
        let parts: Vec<&str> = into.split('/').collect();
        if let [root @ ("src" | "tests"), folders @ .., folder, "mod.rs"] = &parts[..]
            && !folders.is_empty()
        {
            return self.nested_module_list(root, folders, folder);
        }
        let [root @ ("src" | "tests"), folder, "mod.rs"] = parts[..] else {
            return Ok(self.path(into));
        };
        let other = if root == "src" {
            format!("src/{folder}.rs")
        } else {
            format!("tests/{folder}/main.rs")
        };
        let (parent, declaration) = if root == "src" {
            ("src/lib.rs", format!("pub mod {folder};"))
        } else {
            ("tests/mod.rs", format!("mod {folder};"))
        };
        let own_target = root == "tests" && !self.exists(parent);
        let list = if self.exists(into) {
            self.path(into)
        } else if self.exists(&other) {
            self.path(&other)
        } else {
            let list = self.path(if own_target { &other } else { into });
            let about = match (root, folder) {
                ("src", "jobs") => "//! Background jobs: `cargo loco generate job <name>`.\n\n",
                ("src", "notifiers") => "//! Notifiers: `cargo loco generate notifier <name>`.\n\n",
                _ => "",
            };
            files::write(&list, about)?;
            list
        };
        if list.ends_with("main.rs") || !self.exists(parent) {
            return Ok(list);
        }
        self.declare(&self.path(parent), folder, &declaration)?;
        Ok(list)
    }
}

/// The module that `content`, one declaration, declares.
fn declared_module(content: &str) -> Option<&str> {
    let line = content.trim().lines().last()?;
    let line = line.strip_prefix("pub ").unwrap_or(line);
    line.strip_prefix("mod ")?.strip_suffix(';')
}
