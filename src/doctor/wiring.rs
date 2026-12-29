//! `cargo loco doctor --wiring`: code that exists but is never reached.
//!
//! Rust has no autoloading, so a job file nobody declared with `mod`, or
//! declared but never listed in `Hooks::jobs`, compiles and does nothing.
//! Two passes find that:
//!
//! 1. **Static**: every `*.rs` under `src/{controllers,jobs,tasks,mailers,
//!    initializers,models,migrations}` must be declared in its directory's
//!    `mod.rs`, and the directory in `src/lib.rs`.
//! 2. **Runtime**: the app's own hooks are called once with a recorder
//!    installed (see [`record`]), and each job, task, model and migration file
//!    is matched against what they registered.
//!
//! Boot runs the same passes in development ([`warn_at_boot`]), and
//! `db migrate` refuses to run while a migration is not listed
//! ([`check_migrations`]).

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
};

use regex::Regex;

use super::{Check, CheckStatus};
use crate::{app::object::AnyApp, jobs::Jobs, task::Tasks};

/// What the hooks registered while the recorder was installed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Recorded {
    /// `type_name` of each job passed to `Jobs::register` in `Hooks::jobs`.
    pub jobs: Vec<String>,
    /// `type_name` of each task passed to `Tasks::register`.
    pub tasks: Vec<String>,
    /// `type_name` of each model passed to `Models::register`.
    pub models: Vec<String>,
    /// The version of each migration in `Hooks::migrations`.
    pub migrations: Vec<i64>,
}

tokio::task_local! {
    pub(crate) static RECORDER: RefCell<Recorded>;
}

/// Applies `f` to the recorder of the running `check_wiring`; does nothing
/// anywhere else (a failed `try_with`).
pub fn record(f: impl FnOnce(&mut Recorded)) {
    let _ = RECORDER.try_with(|cell| f(&mut cell.borrow_mut()));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Controllers,
    Jobs,
    Tasks,
    Mailers,
    Initializers,
    Models,
    Migrations,
}

impl Kind {
    const ALL: [Self; 7] = [
        Self::Controllers,
        Self::Jobs,
        Self::Tasks,
        Self::Mailers,
        Self::Initializers,
        Self::Models,
        Self::Migrations,
    ];

    const fn dir(self) -> &'static str {
        match self {
            Self::Controllers => "controllers",
            Self::Jobs => "jobs",
            Self::Tasks => "tasks",
            Self::Mailers => "mailers",
            Self::Initializers => "initializers",
            Self::Models => "models",
            Self::Migrations => "migrations",
        }
    }

    /// What "all good" means for this kind, for the summary line.
    const fn done(self) -> &'static str {
        match self {
            Self::Jobs | Self::Tasks | Self::Models => "registered",
            Self::Migrations => "listed",
            Self::Controllers | Self::Mailers | Self::Initializers => "declared",
        }
    }

    /// What a file must contain to be something the runtime pass expects to
    /// find registered (a helper module in `jobs/` is not a job).
    const fn marker(self) -> Option<&'static str> {
        match self {
            Self::Jobs => Some(r"(?m)^[^/\n]*\bimpl\b[^{;]*\bJob\s+for\b"),
            Self::Tasks => Some(r"(?m)^[^/\n]*\bimpl\b[^{;]*\bTask\s+for\b"),
            _ => None,
        }
    }
}

fn make_check(status: CheckStatus, message: String, description: Option<String>) -> Check {
    Check {
        status,
        message,
        description,
    }
}

fn not_ok(message: String, fix: String) -> Check {
    make_check(CheckStatus::NotOk, message, Some(fix))
}

/// Whether `text` has a `mod <name>;` line (any visibility), ignoring
/// commented-out ones.
fn declares(text: &str, name: &str) -> bool {
    Regex::new(&format!(
        r"^\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+{}\s*;",
        regex::escape(name)
    ))
    .is_ok_and(|re| text.lines().any(|line| re.is_match(line)))
}

/// `(stem, path)` of each `*.rs` directly in `dir` except `mod.rs`, by name.
fn module_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut files: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .filter_map(|path| {
            let stem = path.file_stem()?.to_str()?.to_string();
            (stem != "mod").then_some((stem, path))
        })
        .collect();
    files.sort();
    files
}

fn rs_files_under(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rs_files_under(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

/// The name after `impl ... for` matched by `pattern`, to print a fix line
/// that fits the file.
fn type_in(text: &str, pattern: &str) -> Option<String> {
    Regex::new(pattern)
        .ok()?
        .captures(text)
        .map(|c| c[1].to_string())
}

fn pascal(stem: &str) -> String {
    stem.split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// The problem with `stem` (a file of `kind`) given what the hooks
/// registered, if any.
fn runtime_problem(kind: Kind, stem: &str, text: &str, recorded: &Recorded) -> Option<Check> {
    let is_candidate = kind
        .marker()
        .and_then(|marker| Regex::new(marker).ok())
        .is_some_and(|re| re.is_match(text));
    if !is_candidate {
        return None;
    }
    let defined_in = |names: &[String], module: &str| {
        let inner = format!("::{module}::{stem}::");
        let outer = format!("{module}::{stem}::");
        names
            .iter()
            .any(|name| name.contains(&inner) || name.starts_with(&outer))
    };
    match kind {
        Kind::Jobs => {
            if defined_in(&recorded.jobs, "jobs") {
                return None;
            }
            let ty = type_in(text, r"impl\s+Job\s+for\s+(\w+)").unwrap_or_else(|| pascal(stem));
            Some(not_ok(
                format!("Wiring: job `jobs::{stem}::{ty}` is not registered in Hooks::jobs"),
                format!("add: jobs.register::<crate::jobs::{stem}::{ty}>();"),
            ))
        }
        Kind::Tasks => {
            if defined_in(&recorded.tasks, "tasks") {
                return None;
            }
            let ty = type_in(text, r"impl\s+Task\s+for\s+(\w+)").unwrap_or_else(|| pascal(stem));
            Some(not_ok(
                format!("Wiring: task `tasks::{stem}` is not registered in Hooks::tasks"),
                format!("add: tasks.register(tasks::{stem}::{ty});"),
            ))
        }
        _ => None,
    }
}

/// The structs `text` declares with `#[model]`, by name.
fn models_in(text: &str) -> Vec<String> {
    // Other attributes, doc comments and derives may stand between the two.
    Regex::new(r"(?m)^\s*#\[(?:\w+::)*model\b[\s\S]*?^\s*(?:pub(?:\([^)]*\))?\s+)?struct\s+(\w+)")
        .map(|re| re.captures_iter(text).map(|c| c[1].to_string()).collect())
        .unwrap_or_default()
}

/// The `#[model]` structs under `dir` that `Hooks::models` does not list, as
/// `(module path below the crate, struct)`.
fn unlisted_models(dir: &Path, recorded: &Recorded) -> Vec<(String, String)> {
    let mut files = Vec::new();
    rs_files_under(dir, &mut files);
    files.sort();
    let mut missing = Vec::new();
    for path in files {
        let Ok(below) = path.strip_prefix(dir) else {
            continue;
        };
        let mut module = vec!["models".to_string()];
        module.extend(
            below
                .with_extension("")
                .iter()
                .map(|part| part.to_string_lossy().into_owned())
                .filter(|part| part != "mod"),
        );
        let module = module.join("::");
        let text = fs::read_to_string(&path).unwrap_or_default();
        for name in models_in(&text) {
            let (inside, own) = (format!("{module}::"), format!("::{name}"));
            // A module inside the file may hold the struct: match both ends.
            let listed = recorded.models.iter().any(|ty| {
                ty.ends_with(&own)
                    && (ty.contains(&format!("::{inside}")) || ty.starts_with(&inside))
            });
            if !listed {
                missing.push((module.clone(), name));
            }
        }
    }
    missing
}

fn model_problem(module: &str, name: &str) -> Check {
    not_ok(
        format!("Wiring: model `{module}::{name}` is not registered in Hooks::models"),
        format!("add: models.register::<crate::{module}::{name}>();"),
    )
}

/// The version in a migration's file name: `m20261202_101500_create_posts`
/// is `20261202101500`. `None` for a helper module.
fn migration_version(stem: &str) -> Option<i64> {
    let mut digits = String::new();
    for part in stem.strip_prefix('m')?.split('_') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            break;
        }
        digits.push_str(part);
    }
    digits.parse().ok()
}

/// The migration files of `dir` that `Hooks::migrations` does not list. One
/// that `mod.rs` mentions in a comment is left out on purpose.
fn unlisted_migrations(dir: &Path, recorded: &Recorded) -> Vec<String> {
    let mod_rs = fs::read_to_string(dir.join("mod.rs")).unwrap_or_default();
    let commented_out = |stem: &str| {
        mod_rs
            .lines()
            .filter_map(|line| line.split_once("//"))
            .any(|(_, comment)| mentions(comment, stem))
    };
    let folders = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join("mod.rs").is_file())
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_string()));
    let mut stems: Vec<String> = module_files(dir)
        .into_iter()
        .map(|(stem, _)| stem)
        .chain(folders)
        .filter(|stem| {
            migration_version(stem).is_some_and(|version| !recorded.migrations.contains(&version))
        })
        .filter(|stem| !commented_out(stem))
        .collect();
    stems.sort();
    stems
}

/// Whether `text` has the identifier `name`.
fn mentions(text: &str, name: &str) -> bool {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|word| word == name)
}

fn migration_problem(stem: &str) -> Check {
    not_ok(
        format!("Wiring: migration `{stem}` is not listed in Hooks::migrations, so it never runs"),
        format!("add: {stem}, to the `migrations!` list in src/migrations/mod.rs"),
    )
}

/// Whether some other file under `src/` mentions the mailer `stem`.
fn mailer_is_referenced(src: &Path, own: &Path, stem: &str) -> bool {
    let Ok(re) = Regex::new(&format!(
        r"mailers::(?:\{{[^}}]*\b)?{}\b",
        regex::escape(stem)
    )) else {
        return true;
    };
    let mut files = Vec::new();
    rs_files_under(src, &mut files);
    files
        .iter()
        .filter(|path| *path != own)
        .filter_map(|path| fs::read_to_string(path).ok())
        .any(|text| re.is_match(&text))
}

fn plural(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

/// The static pass, and with `recorded` the runtime pass, for one directory.
fn check_kind(kind: Kind, root: &Path, recorded: Option<&Recorded>) -> Vec<Check> {
    let dir_name = kind.dir();
    let src = root.join("src");
    let dir = src.join(dir_name);
    if !dir.is_dir() {
        return if src.join(format!("{dir_name}.rs")).is_file() {
            vec![make_check(
                CheckStatus::NotConfigure,
                format!("Wiring: src/{dir_name}.rs is a single-file module"),
                Some(format!(
                    "its wiring is not checked; use src/{dir_name}/mod.rs to have it checked"
                )),
            )]
        } else {
            vec![]
        };
    }
    let files = module_files(&dir);
    if kind == Kind::Migrations {
        // The macro list both declares and registers; what it lacks is one
        // problem, with one line to add.
        let Some(recorded) = recorded else {
            return vec![];
        };
        let missing = unlisted_migrations(&dir, recorded);
        return if !missing.is_empty() {
            missing.iter().map(|m| migration_problem(m)).collect()
        } else if files.is_empty() {
            vec![]
        } else {
            vec![all_good(kind, files.len())]
        };
    }
    let has_namespaces = kind == Kind::Controllers && !folders_in(&dir).is_empty();
    if files.is_empty() && !has_namespaces {
        return vec![];
    }
    let Ok(mod_rs) = fs::read_to_string(dir.join("mod.rs")) else {
        return vec![make_check(
            CheckStatus::NotConfigure,
            format!("Wiring: src/{dir_name} has no mod.rs"),
            Some("its wiring is not checked".to_string()),
        )];
    };

    let mut found = Vec::new();
    let crate_root = ["lib.rs", "main.rs"]
        .iter()
        .find_map(|name| fs::read_to_string(src.join(name)).ok().map(|t| (*name, t)));
    if let Some((name, text)) = crate_root
        && !declares(&text, dir_name)
    {
        found.push(not_ok(
            format!("Wiring: src/{dir_name} is not declared in src/{name}"),
            format!("add: pub mod {dir_name};"),
        ));
    }

    for (stem, path) in &files {
        if !declares(&mod_rs, stem) {
            found.push(not_ok(
                format!(
                    "Wiring: src/{dir_name}/{stem}.rs is not declared in src/{dir_name}/mod.rs"
                ),
                format!("add: pub mod {stem};"),
            ));
            continue;
        }
        if let Some(recorded) = recorded {
            let text = fs::read_to_string(path).unwrap_or_default();
            found.extend(runtime_problem(kind, stem, &text, recorded));
        }
        if kind == Kind::Mailers && !mailer_is_referenced(&src, path, stem) {
            found.push(make_check(
                CheckStatus::NotConfigure,
                format!("Wiring: mailer `mailers::{stem}` is never referenced outside its module"),
                None,
            ));
        }
    }

    if kind == Kind::Controllers {
        found.extend(undeclared_below(&src, dir_name));
    }

    if kind == Kind::Models
        && let Some(recorded) = recorded
    {
        // A file nobody declared is reported once, for that.
        let undeclared = |module: &str| {
            files
                .iter()
                .any(|(stem, _)| module == format!("models::{stem}") && !declares(&mod_rs, stem))
        };
        found.extend(
            unlisted_models(&dir, recorded)
                .iter()
                .filter(|(module, _)| !undeclared(module))
                .map(|(module, name)| model_problem(module, name)),
        );
    }

    if found.is_empty() {
        vec![all_good(kind, files.len())]
    } else {
        found
    }
}

/// The modules directly in `dir` that are folders, by name.
fn folders_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join("mod.rs").is_file())
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_string()))
        .collect();
    names.sort();
    names
}

/// What the namespaces in `folder` (`controllers`, `controllers/admin`) do not
/// declare: a folder with a `mod.rs`, or a file in one.
fn undeclared_below(src: &Path, folder: &str) -> Vec<Check> {
    let mut found = Vec::new();
    let parent = fs::read_to_string(src.join(folder).join("mod.rs")).unwrap_or_default();
    for name in folders_in(&src.join(folder)) {
        let inner = format!("{folder}/{name}");
        if !declares(&parent, &name) {
            found.push(not_ok(
                format!("Wiring: src/{inner} is not declared in src/{folder}/mod.rs"),
                format!("add: pub mod {name};"),
            ));
            continue;
        }
        let list = fs::read_to_string(src.join(&inner).join("mod.rs")).unwrap_or_default();
        for (stem, _) in module_files(&src.join(&inner)) {
            if !declares(&list, &stem) {
                found.push(not_ok(
                    format!("Wiring: src/{inner}/{stem}.rs is not declared in src/{inner}/mod.rs"),
                    format!("add: pub mod {stem};"),
                ));
            }
        }
        found.extend(undeclared_below(src, &inner));
    }
    found
}

fn all_good(kind: Kind, files: usize) -> Check {
    make_check(
        CheckStatus::Ok,
        format!(
            "Wiring: {}: {}, all {}",
            kind.dir(),
            plural(files),
            kind.done()
        ),
        None,
    )
}

/// Calls the app's hooks with the recorder installed.
fn record_hooks(hooks: AnyApp) -> Recorded {
    RECORDER.sync_scope(RefCell::new(Recorded::default()), || {
        hooks.jobs(&mut Jobs::new());
        hooks.tasks(&mut Tasks::default());
        #[cfg(loco_db)]
        {
            let _ = crate::describe::models_of(hooks);
            let migrations = hooks.migrations().list();
            record(|recorded| {
                recorded.migrations = migrations.into_iter().map(|(version, _)| version).collect();
            });
        }
        RECORDER.with(RefCell::take)
    })
}

/// The app's source directory, when the process runs in it: a checkout, not a
/// deployed binary. The crate there must be the app's own.
pub fn source_root(hooks: AnyApp) -> Option<PathBuf> {
    let root = std::env::current_dir().ok()?;
    is_source_of(&root, hooks.app_name()).then_some(root)
}

fn is_source_of(root: &Path, app: &str) -> bool {
    let Ok(manifest) = fs::read_to_string(root.join("Cargo.toml")) else {
        return false;
    };
    root.join("src").is_dir() && names(&manifest).any(|name| name.replace('-', "_") == app)
}

/// The values of the lines `name = ".."`. Without a regex: every start of the app
/// in development asks, and compiling one takes longer than reading the file.
fn names(manifest: &str) -> impl Iterator<Item = &str> {
    manifest.lines().filter_map(|line| {
        let value = line.strip_prefix("name")?.trim_start().strip_prefix('=')?;
        let (name, _) = value.trim_start().strip_prefix('"')?.split_once('"')?;
        Some(name)
    })
}

/// Fails when a migration file exists that `Hooks::migrations` does not list.
///
/// The `migrations!` macro refuses to compile such a file, but Cargo does not
/// rebuild the crate because a file nobody mentions was added. Looks only when
/// the process runs in the app's source directory.
#[cfg(loco_db)]
pub fn check_migrations(hooks: AnyApp) -> crate::Result<()> {
    source_root(hooks).map_or(Ok(()), |root| check_migrations_in(hooks, &root))
}

#[cfg(loco_db)]
fn check_migrations_in(hooks: AnyApp, root: &Path) -> crate::Result<()> {
    let recorded = Recorded {
        migrations: hooks.migrations().list().into_iter().map(|m| m.0).collect(),
        ..Recorded::default()
    };
    let missing = unlisted_migrations(&root.join("src/migrations"), &recorded);
    if missing.is_empty() {
        return Ok(());
    }
    Err(crate::Error::coded(
        "unlisted_migrations",
        never_run(&missing),
        list_them(&missing),
    ))
}

#[cfg(loco_db)]
fn never_run(missing: &[String]) -> String {
    let names = missing.join("`, `");
    format!("the migration `{names}` is not listed, so it would never run")
}

#[cfg(loco_db)]
fn list_them(missing: &[String]) -> String {
    format!(
        "add `{},` to the `migrations!` list in src/migrations/mod.rs, or name it there in a \
         comment to leave it out",
        missing.join(", ")
    )
}

/// The models of the app's source that `Hooks::models` does not list, as notes
/// for the commands that print or use the list.
#[cfg(all(loco_db, feature = "cli"))]
pub fn unlisted_model_notes(hooks: AnyApp) -> Vec<String> {
    let Some(root) = source_root(hooks) else {
        return vec![];
    };
    let recorded = record_hooks(hooks);
    unlisted_models(&root.join("src/models"), &recorded)
        .iter()
        .map(|(module, name)| {
            let check = model_problem(module, name);
            format!(
                "{}. {}",
                check.message,
                check.description.unwrap_or_default()
            )
        })
        .collect()
}

/// Logs every job, task, model or migration that exists and is not registered.
///
/// Once per process, and only when `root` finds the app's source directory.
pub fn warn_at_boot(hooks: AnyApp, root: fn(AnyApp) -> Option<PathBuf>) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if let Some(root) = root(hooks) {
        ONCE.call_once(|| {
            for check in check(hooks, &root).iter().filter(|check| !check.valid()) {
                tracing::warn!(
                    fix = check.description.as_deref().unwrap_or_default(),
                    "{}",
                    check.message
                );
            }
        });
    }
}

pub fn check(hooks: AnyApp, root: &Path) -> Vec<Check> {
    if !root.join("src").is_dir() {
        return vec![make_check(
            CheckStatus::NotConfigure,
            "Wiring: no src/ directory here".to_string(),
            Some("run `cargo loco doctor --wiring` from the app root".to_string()),
        )];
    }
    let recorded = record_hooks(hooks);
    let unread = crate::boot::drawn_routes_of(hooks).unread_parameters();
    Kind::ALL
        .iter()
        .flat_map(|kind| check_kind(*kind, root, Some(&recorded)))
        .chain(draws_check(root))
        .chain(unread_check(&unread))
        .collect()
}

/// More than one `fn draw` in `src/routes.rs`, as a warning: an app may have one for each
/// `#[cfg(..)]`, but this build has only one of them, so nothing here sees the routes of the others.
fn draws_check(root: &Path) -> Option<Check> {
    let text = fs::read_to_string(root.join("src/routes.rs")).ok()?;
    let draw =
        Regex::new(r"(?m)^[^/\n]*\bfn\s+draw\s*\(\s*(?:mut\s+)?\w+\s*:[^)]*\bRouteSet\b").ok()?;
    let lines: Vec<String> = draw
        .find_iter(&text)
        .map(|found| (text[..found.start()].matches('\n').count() + 1).to_string())
        .collect();
    (lines.len() > 1).then(|| {
        make_check(
            CheckStatus::NotConfigure,
            format!("Wiring: src/routes.rs has {} `fn draw`", lines.len()),
            Some(format!(
                "at lines {}. Only the one this build compiles is checked; draw a route in each \
                 build that needs it",
                lines.join(" and ")
            )),
        )
    })
}

/// The parameters of routes that their handlers do not read, as an error: the boot refuses them.
fn unread_check(unread: &[String]) -> Option<Check> {
    (!unread.is_empty()).then(|| {
        make_check(
            CheckStatus::NotOk,
            format!("Wiring: {} route parameter(s) nobody reads", unread.len()),
            Some(unread.join("\n   ")),
        )
    })
}

#[cfg(test)]
mod tests {
    use tree_fs::{Tree, TreeBuilder};

    use super::*;
    use crate::app::AppContext;

    fn app(files: &[(&str, &str)]) -> Tree {
        let mut builder = TreeBuilder::default();
        for (path, content) in files {
            builder = builder.add_file(path, content);
        }
        builder.create().expect("fixture")
    }

    fn statuses(checks: &[Check]) -> Vec<&CheckStatus> {
        checks.iter().map(|c| &c.status).collect()
    }

    const JOB: &str = "impl Job for DigestJob {}";

    #[test]
    fn a_route_parameter_nobody_reads_is_an_error() {
        struct Unread;
        impl crate::app::Hooks for Unread {
            fn app_name() -> &'static str {
                "unread"
            }
            #[cfg(loco_db)]
            fn migrations() -> loco_orm::migrate::Migrations {
                loco_orm::migrate::Migrations::new()
            }
            fn routes(routes: &mut crate::controller::RouteSet) {
                routes.get("/x/{id}", || async { "x" });
            }
        }
        let tree = app(&[("src/lib.rs", "")]);
        let checks = check(crate::app::object::hooks_of::<Unread>(), &tree.root);
        let found: Vec<_> = checks
            .iter()
            .filter(|check| check.to_string().contains("does not read `{id}`"))
            .collect();
        assert_eq!(found.len(), 1, "{checks:#?}");
        assert!(!found[0].valid(), "the boot refuses it too");
    }

    #[test]
    fn more_than_one_draw_is_a_warning() {
        let two =
            "use x;\n\n#[cfg(not(feature = \"admin\"))]\npub fn draw(routes: &mut RouteSet) {}\n\n\
                   #[cfg(feature = \"admin\")]\npub fn draw(\n    routes: &mut RouteSet,\n) {}\n";
        let tree = app(&[("src/routes.rs", two)]);
        let found = draws_check(&tree.root).expect("a warning");
        assert!(found.valid(), "it fails nothing");
        assert!(found.message.contains("2 `fn draw`"), "{found}");
        assert!(found.to_string().contains("lines 4 and 7"), "{found}");
        #[cfg(loco_db)]
        assert!(
            check(
                crate::app::object::hooks_of::<crate::tests_cfg::db::AppHook>(),
                &tree.root
            )
            .iter()
            .any(|check| check.message == found.message),
            "doctor --wiring reports it"
        );

        let one = "// fn draw(routes: &mut RouteSet)\npub fn draw(routes: &mut RouteSet) {}\n\
                   fn draw_admin(routes: &mut RouteSet) {}\nimpl Card {\n    fn draw(&self) {}\n}\n";
        assert!(draws_check(&app(&[("src/routes.rs", one)]).root).is_none());
        assert!(draws_check(&app(&[("src/lib.rs", "")]).root).is_none());
    }

    #[test]
    fn an_undeclared_file_is_not_ok_and_names_the_line_to_add() {
        let tree = app(&[
            ("src/lib.rs", "pub mod jobs;\n"),
            ("src/jobs/mod.rs", "pub mod digest;\n"),
            ("src/jobs/digest.rs", JOB),
            ("src/jobs/report.rs", JOB),
        ]);
        let checks = check_kind(Kind::Jobs, &tree.root, None);
        assert_eq!(statuses(&checks), [&CheckStatus::NotOk]);
        assert!(checks[0]
            .message
            .contains("src/jobs/report.rs is not declared in src/jobs/mod.rs"));
        assert_eq!(
            checks[0].description.as_deref(),
            Some("add: pub mod report;")
        );
    }

    #[test]
    fn a_namespace_is_checked_too() {
        let app = app(&[
            ("src/lib.rs", "pub mod controllers;"),
            ("src/controllers/mod.rs", "pub mod home;\npub mod admin;"),
            ("src/controllers/home.rs", ""),
            ("src/controllers/admin/mod.rs", "pub mod posts;"),
            ("src/controllers/admin/posts.rs", ""),
            ("src/controllers/admin/users.rs", ""),
            ("src/controllers/shop/mod.rs", ""),
        ]);
        let text = check_kind(Kind::Controllers, &app.root, None)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text.contains("src/controllers/admin/users.rs is not declared"),
            "{text}"
        );
        assert!(
            text.contains("src/controllers/shop is not declared"),
            "{text}"
        );
        assert!(!text.contains("posts"), "{text}");
    }

    #[test]
    fn declared_files_are_ok() {
        let tree = app(&[
            ("src/lib.rs", "pub mod jobs;\n"),
            (
                "src/jobs/mod.rs",
                "pub mod digest;\nmod report;\npub(crate) mod z;\n",
            ),
            ("src/jobs/digest.rs", ""),
            ("src/jobs/report.rs", ""),
            ("src/jobs/z.rs", ""),
        ]);
        let checks = check_kind(Kind::Jobs, &tree.root, None);
        assert_eq!(statuses(&checks), [&CheckStatus::Ok]);
        assert_eq!(checks[0].message, "Wiring: jobs: 3 files, all registered");
    }

    #[test]
    fn a_commented_out_mod_does_not_count() {
        let tree = app(&[
            ("src/lib.rs", "pub mod tasks;\n"),
            ("src/tasks/mod.rs", "// pub mod foo;\n   // mod foo;\n"),
            ("src/tasks/foo.rs", ""),
        ]);
        let checks = check_kind(Kind::Tasks, &tree.root, None);
        assert_eq!(statuses(&checks), [&CheckStatus::NotOk]);
    }

    #[test]
    fn a_directory_missing_from_lib_rs_is_not_ok() {
        let tree = app(&[
            ("src/lib.rs", "pub mod app;\n"),
            ("src/tasks/mod.rs", "pub mod foo;\n"),
            ("src/tasks/foo.rs", ""),
        ]);
        let checks = check_kind(Kind::Tasks, &tree.root, None);
        assert_eq!(statuses(&checks), [&CheckStatus::NotOk]);
        assert_eq!(
            checks[0].description.as_deref(),
            Some("add: pub mod tasks;")
        );
    }

    #[test]
    fn a_single_file_module_is_reported_not_failed() {
        let tree = app(&[("src/lib.rs", "pub mod jobs;\n"), ("src/jobs.rs", "")]);
        let checks = check_kind(Kind::Jobs, &tree.root, None);
        assert_eq!(statuses(&checks), [&CheckStatus::NotConfigure]);
    }

    #[test]
    fn an_unreferenced_mailer_is_a_warning_only() {
        let tree = app(&[
            ("src/lib.rs", "pub mod mailers;\n"),
            ("src/mailers/mod.rs", "pub mod invite;\npub mod auth;\n"),
            ("src/mailers/invite.rs", ""),
            ("src/mailers/auth.rs", ""),
            (
                "src/controllers/users.rs",
                "use crate::mailers::auth::AuthMailer;",
            ),
        ]);
        let checks = check_kind(Kind::Mailers, &tree.root, None);
        assert_eq!(statuses(&checks), [&CheckStatus::NotConfigure]);
        assert!(checks[0]
            .message
            .contains("`mailers::invite` is never referenced"));
        assert!(
            checks.iter().all(Check::valid),
            "a warning does not fail the run"
        );
    }

    #[test]
    fn runtime_matching_uses_the_module_path() {
        let recorded = Recorded {
            jobs: vec!["myapp::jobs::digest::DigestJob".to_string()],
            tasks: vec!["myapp::tasks::cleanup::Cleanup".to_string()],
            ..Recorded::default()
        };
        let miss = |kind, stem, text: &str| runtime_problem(kind, stem, text, &recorded);
        assert!(miss(Kind::Jobs, "digest", JOB).is_none());
        assert!(miss(Kind::Tasks, "cleanup", "impl Task for Cleanup {}").is_none());
        assert!(miss(Kind::Controllers, "posts", "pub fn routes() {}").is_none());

        // `digest_v2` is a different module from `digest`.
        let v2 = miss(Kind::Jobs, "digest_v2", JOB).expect("not registered");
        assert!(v2.message.contains("is not registered in Hooks::jobs"));
        assert_eq!(
            v2.description.as_deref(),
            Some("add: jobs.register::<crate::jobs::digest_v2::DigestJob>();")
        );
        let task = miss(Kind::Tasks, "report", "impl Task for Report {}").expect("not registered");
        assert_eq!(
            task.description.as_deref(),
            Some("add: tasks.register(tasks::report::Report);")
        );
        // A helper module that is no job/task/controller is left alone.
        assert!(miss(Kind::Jobs, "helpers", "pub fn retry() {}").is_none());
        assert!(miss(Kind::Controllers, "shared", "pub fn render() {}").is_none());
    }

    #[test]
    fn markers_need_a_real_impl_not_a_mention() {
        let recorded = Recorded::default();
        let miss = |kind, text: &str| runtime_problem(kind, "x", text, &recorded);
        // Mentioned in a comment or a use, not implemented.
        assert!(miss(Kind::Jobs, "// impl Job for X").is_none());
        assert!(miss(Kind::Jobs, "use loco_rs::jobs::Job;").is_none());
        assert!(miss(Kind::Tasks, "// impl Task for X").is_none());
        assert!(miss(Kind::Controllers, "pub fn routes_for_tests() {}").is_none());
        // Generic impl blocks still count.
        assert!(miss(Kind::Jobs, "impl<T> Job for W<T> {}").is_some());
    }

    #[test]
    fn a_cfg_attribute_on_the_same_line_still_declares_the_module() {
        assert!(declares("#[cfg(test)] mod foo;\n", "foo"));
        assert!(declares(
            "#[cfg(feature = \"a\")] #[allow(x)] pub mod foo;\n",
            "foo"
        ));
        assert!(!declares("// #[cfg(test)] mod foo;\n", "foo"));
    }

    #[test]
    fn a_model_missing_from_the_hook_is_not_ok_wherever_it_is_declared() {
        let tree = app(&[
            ("src/lib.rs", "pub mod models;\n"),
            (
                "src/models/mod.rs",
                "pub mod post;\npub mod blog;\npub mod helper;\n",
            ),
            (
                "src/models/post.rs",
                "/// One post.\n#[model(crate = loco_rs::orm, timestamps)]\n#[belongs_to(user: User)]\n\
                 pub struct Post {}\n#[loco_rs::orm::model]\nstruct Draft {}\n",
            ),
            (
                "src/models/helper.rs",
                "// #[model]\npub struct NotAModel;\n",
            ),
            ("src/models/blog/mod.rs", "pub mod tag;\n"),
            ("src/models/blog/tag.rs", "#[model]\npub struct Tag {}\n"),
        ]);
        let mut recorded = Recorded {
            models: vec![
                "app::models::post::Post".to_string(),
                // The same name elsewhere is another model.
                "app::other::Tag".to_string(),
            ],
            ..Recorded::default()
        };
        let checks = check_kind(Kind::Models, &tree.root, Some(&recorded));
        assert_eq!(statuses(&checks), [&CheckStatus::NotOk; 2]);
        assert_eq!(
            checks[0].message,
            "Wiring: model `models::blog::tag::Tag` is not registered in Hooks::models"
        );
        assert_eq!(
            checks[1].description.as_deref(),
            Some("add: models.register::<crate::models::post::Draft>();")
        );

        recorded.models.extend([
            "app::models::blog::tag::Tag".to_string(),
            "app::models::post::Draft".to_string(),
        ]);
        let checks = check_kind(Kind::Models, &tree.root, Some(&recorded));
        assert_eq!(checks[0].message, "Wiring: models: 2 files, all registered");
    }

    #[test]
    fn a_migration_missing_from_the_list_is_not_ok() {
        let tree = app(&[
            ("src/lib.rs", "pub mod migrations;\n"),
            (
                "src/migrations/mod.rs",
                "loco_rs::orm::migrations!(crate = loco_rs::orm;\n    m20260101_000001_posts,\n    \
                 // m20260103_000001_later,\n);\n",
            ),
            ("src/migrations/m20260101_000001_posts.rs", ""),
            ("src/migrations/m20260102_000001_comments.rs", ""),
            ("src/migrations/m20260103_000001_later.rs", ""),
            ("src/migrations/helpers.rs", ""),
        ]);
        let mut recorded = Recorded {
            migrations: vec![20_260_101_000_001],
            ..Recorded::default()
        };
        let checks = check_kind(Kind::Migrations, &tree.root, Some(&recorded));
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].status, CheckStatus::NotOk);
        assert_eq!(
            checks[0].message,
            "Wiring: migration `m20260102_000001_comments` is not listed in Hooks::migrations, so \
             it never runs"
        );

        recorded.migrations.push(20_260_102_000_001);
        let checks = check_kind(Kind::Migrations, &tree.root, Some(&recorded));
        assert_eq!(statuses(&checks), [&CheckStatus::Ok]);
    }

    #[test]
    fn only_the_apps_own_crate_is_its_source() {
        let tree = app(&[
            (
                "Cargo.toml",
                "[package]\nname = \"my-app\"\n[dependencies]\nother = \"1\"\n",
            ),
            ("src/lib.rs", ""),
        ]);
        assert!(is_source_of(&tree.root, "my_app"));
        assert!(!is_source_of(&tree.root, "other"));
        assert!(!is_source_of(&tree.root.join("src"), "my_app"));
    }

    #[test]
    fn the_names_in_a_manifest_are_the_ones_the_pattern_finds() {
        let manifest = "[package]\nname = \"my-app\"\nname=\"tight\"\nname\t=  \"tabs\" # why\n\
             # name = \"comment\"\n name = \"indented\"\nnames = \"other\"\nname = 'single'\n\
             name = \"open\nrust-version = \"1.95\"\r\n[[bin]]\r\nname = \"my_app-cli\"\r\n";
        let found: Vec<_> = names(manifest).collect();
        assert_eq!(found, ["my-app", "tight", "tabs", "my_app-cli"]);
    }

    #[test]
    fn a_controller_is_never_reported_as_unrouted() {
        let recorded = Recorded::default();
        assert!(
            runtime_problem(Kind::Controllers, "pages", "pub fn routes() {}", &recorded).is_none()
        );
    }

    #[cfg(loco_db)]
    #[test]
    fn an_unlisted_migration_stops_the_commands_that_run_migrations() {
        let list = "loco_rs::orm::migrations!(crate = loco_rs::orm;\n";
        let files = |list: String| {
            app(&[
                ("src/migrations/mod.rs", list.as_str()),
                ("src/migrations/m20260102_000001_comments.rs", ""),
            ])
        };
        let tree = files(format!("{list});\n"));
        let error = check_migrations_in(
            crate::app::object::hooks_of::<crate::tests_cfg::db::AppHook>(),
            &tree.root,
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.starts_with(
                "the migration `m20260102_000001_comments` is not listed, so it would never run"
            ),
            "{error}"
        );

        let tree = files(format!("{list}    // m20260102_000001_comments,\n);\n"));
        check_migrations_in(
            crate::app::object::hooks_of::<crate::tests_cfg::db::AppHook>(),
            &tree.root,
        )
        .unwrap();
    }

    #[test]
    fn a_job_is_checked_against_hooks_jobs() {
        let job = "impl Job for NotifyJob {\n    type Args = Post;\n}\n";
        let missing = runtime_problem(Kind::Jobs, "notify_job", job, &Recorded::default())
            .expect("not registered");
        assert_eq!(missing.status, CheckStatus::NotOk);
        assert!(missing
            .message
            .contains("job `jobs::notify_job::NotifyJob` is not registered in Hooks::jobs"));
        assert_eq!(
            missing.description.as_deref(),
            Some("add: jobs.register::<crate::jobs::notify_job::NotifyJob>();")
        );

        let recorded = Recorded {
            jobs: vec!["app::jobs::notify_job::NotifyJob".to_string()],
            ..Recorded::default()
        };
        assert!(runtime_problem(Kind::Jobs, "notify_job", job, &recorded).is_none());
        assert!(runtime_problem(Kind::Jobs, "helpers", "fn helper() {}", &recorded).is_none());
    }

    #[test]
    fn a_full_pass_reports_the_failures_and_a_green_line_for_the_rest() {
        let tree = app(&[
            ("src/lib.rs", "pub mod controllers;\npub mod jobs;\n"),
            ("src/controllers/mod.rs", "pub mod posts;\n"),
            ("src/controllers/posts.rs", "pub fn routes() {}"),
            ("src/jobs/mod.rs", "pub mod digest;\npub mod mail;\n"),
            ("src/jobs/digest.rs", JOB),
            ("src/jobs/mail.rs", "impl Job for MailJob {}"),
        ]);
        let recorded = Recorded {
            jobs: vec!["myapp::jobs::mail::MailJob".to_string()],
            ..Recorded::default()
        };
        let ctl = check_kind(Kind::Controllers, &tree.root, Some(&recorded));
        assert_eq!(ctl[0].message, "Wiring: controllers: 1 file, all declared");
        let jobs = check_kind(Kind::Jobs, &tree.root, Some(&recorded));
        assert_eq!(jobs.len(), 1);
        assert!(jobs[0].message.contains("jobs::digest::DigestJob"));
        assert!(!jobs[0].valid());
    }

    #[test]
    fn the_recorder_records_inside_its_scope_only() {
        // Outside any scope: nothing to observe, and it must not panic.
        crate::doctor::record_job("app::jobs::j::J");
        assert!(RECORDER.try_with(|_| ()).is_err());

        let recorded = RECORDER.sync_scope(RefCell::new(Recorded::default()), || {
            crate::doctor::record_job("app::jobs::j::J");
            crate::doctor::record_task("app::tasks::t::T");
            RECORDER.with(RefCell::take)
        });
        assert_eq!(recorded.jobs, ["app::jobs::j::J"]);
        assert_eq!(recorded.tasks, ["app::tasks::t::T"]);
    }

    #[tokio::test]
    async fn jobs_and_tasks_register_record_what_they_are_given() {
        use crate::task::{Task, TaskInfo, Vars};

        struct ProbeJob;
        impl crate::jobs::Job for ProbeJob {
            type Args = crate::jobs::Json<i32>;
            async fn perform(_ctx: &AppContext, _args: Self::Args) -> crate::Result<()> {
                Ok(())
            }
        }

        struct ProbeTask;
        impl Task for ProbeTask {
            fn task(&self) -> TaskInfo {
                TaskInfo {
                    name: "probe".to_string(),
                    detail: String::new(),
                }
            }
            async fn run(&self, _ctx: &AppContext, _vars: &Vars) -> crate::Result<()> {
                Ok(())
            }
        }

        let recorded = RECORDER
            .scope(RefCell::new(Recorded::default()), async {
                Jobs::new().register::<ProbeJob>();
                Tasks::default().register(ProbeTask);
                RECORDER.with(RefCell::take)
            })
            .await;
        assert!(
            recorded.jobs[0].ends_with("ProbeJob"),
            "{:?}",
            recorded.jobs
        );
        assert!(
            recorded.tasks[0].ends_with("ProbeTask"),
            "{:?}",
            recorded.tasks
        );

        // Outside the scope the same calls leave nothing behind.
        Jobs::new().register::<ProbeJob>();
        Tasks::default().register(ProbeTask);
        assert!(RECORDER.try_with(|_| ()).is_err());
    }

    #[cfg(loco_db)]
    #[test]
    fn the_hooks_are_called_to_see_what_they_register() {
        let recorded =
            record_hooks(crate::app::object::hooks_of::<crate::tests_cfg::db::AppHook>());
        assert!(
            recorded.tasks.iter().any(|t| t.ends_with("::Foo")),
            "{recorded:?}"
        );
        assert!(
            recorded.tasks.iter().any(|t| t.ends_with("::ParseArgs")),
            "{recorded:?}"
        );
    }

    #[cfg(loco_db)]
    #[test]
    fn without_a_src_directory_it_asks_for_the_app_root() {
        let tree = app(&[("README.md", "")]);
        let checks = check(
            crate::app::object::hooks_of::<crate::tests_cfg::db::AppHook>(),
            &tree.root,
        );
        assert_eq!(statuses(&checks), [&CheckStatus::NotConfigure]);
        assert!(checks[0].valid());
    }
}
