//! `cargo loco doctor --wiring`: code that exists but is never reached.
//!
//! Rust has no autoloading, so a worker file nobody declared with `mod`, or
//! declared but never passed to `queue.register`, compiles and does nothing.
//! Two passes find that:
//!
//! 1. **Static**: every `*.rs` under `src/{controllers,jobs,workers,tasks,
//!    mailers,initializers}` must be declared in its directory's `mod.rs`, and the
//!    directory in `src/lib.rs`.
//! 2. **Runtime**: the app's own hooks are called once with a recorder
//!    installed (see [`record`]), and each job, worker, task and controller file is
//!    matched against what they registered.

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
};

use regex::Regex;

use super::{Check, CheckStatus};
use crate::{
    app::{AppContext, Hooks},
    bgworker::Queue,
    jobs::Jobs,
    task::Tasks,
    Result,
};

/// What the hooks registered while the recorder was installed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Recorded {
    /// `type_name` of each worker passed to `Queue::register*`.
    pub workers: Vec<String>,
    /// `type_name` of each job passed to `Jobs::register` in `Hooks::jobs`.
    pub jobs: Vec<String>,
    /// `type_name` of each task passed to `Tasks::register`.
    pub tasks: Vec<String>,
    /// Source file of each `Routes::new()` / `Routes::at()` call.
    pub route_files: Vec<String>,
    /// `connect_workers` failed, so the worker list is incomplete.
    pub workers_unknown: bool,
    /// `workers.mode` is not `BackgroundQueue`, so an unregistered worker still
    /// runs and is only reported as a warning.
    pub workers_optional: bool,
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
    Workers,
    Tasks,
    Mailers,
    Initializers,
}

impl Kind {
    const ALL: [Self; 6] = [
        Self::Controllers,
        Self::Jobs,
        Self::Workers,
        Self::Tasks,
        Self::Mailers,
        Self::Initializers,
    ];

    const fn dir(self) -> &'static str {
        match self {
            Self::Controllers => "controllers",
            Self::Jobs => "jobs",
            Self::Workers => "workers",
            Self::Tasks => "tasks",
            Self::Mailers => "mailers",
            Self::Initializers => "initializers",
        }
    }

    /// What "all good" means for this kind, for the summary line.
    const fn done(self) -> &'static str {
        match self {
            Self::Controllers => "routed",
            Self::Jobs | Self::Workers | Self::Tasks => "registered",
            Self::Mailers | Self::Initializers => "declared",
        }
    }

    /// What a file must contain to be something the runtime pass expects to
    /// find registered (a helper module in `workers/` is not a worker).
    const fn marker(self) -> Option<&'static str> {
        match self {
            Self::Controllers => Some(r"(?m)^[^/\n]*\bfn\s+routes\s*\("),
            Self::Jobs => Some(r"(?m)^[^/\n]*\bimpl\b[^{;]*\bJob\s+for\b"),
            Self::Workers => Some(r"(?m)^[^/\n]*\bimpl\b[^{;]*\bBackgroundWorker\s*<[^{;]*\bfor\b"),
            Self::Tasks => Some(r"(?m)^[^/\n]*\bimpl\b[^{;]*\bTask\s+for\b"),
            Self::Mailers | Self::Initializers => None,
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
fn runtime_problem(
    kind: Kind,
    stem: &str,
    text: &str,
    recorded: &Recorded,
    app_rs: &str,
) -> Option<Check> {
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
            let message =
                format!("Wiring: job `jobs::{stem}::{ty}` is not registered in Hooks::jobs");
            let fix = format!("add: jobs.register::<crate::jobs::{stem}::{ty}>();");
            if recorded.workers_optional {
                // Outside `BackgroundQueue` `perform_later` runs the job in
                // place; it breaks only once the mode is switched.
                return Some(make_check(
                    CheckStatus::NotConfigure,
                    format!("{message} (workers.mode is not BackgroundQueue)"),
                    Some(format!(
                        "{fix} It is needed once you switch to BackgroundQueue."
                    )),
                ));
            }
            Some(not_ok(message, fix))
        }
        Kind::Workers if !recorded.workers_unknown => {
            if defined_in(&recorded.workers, "workers") {
                return None;
            }
            let ty = type_in(
                text,
                r"impl(?:<[^>]*>)?\s+BackgroundWorker<[^>]*>\s+for\s+(\w+)",
            )
            .unwrap_or_else(|| "Worker".to_string());
            let message = format!(
                "Wiring: worker `workers::{stem}::{ty}` is not registered in Hooks::connect_workers"
            );
            let fix =
                format!("add: queue.register(crate::workers::{stem}::{ty}::build(ctx)).await?;");
            if recorded.workers_optional {
                // Outside `BackgroundQueue` the job still runs without
                // registration; it breaks only once the mode is switched.
                return Some(make_check(
                    CheckStatus::NotConfigure,
                    format!("{message} (workers.mode is not BackgroundQueue)"),
                    Some(format!(
                        "{fix} It is needed once you switch to BackgroundQueue."
                    )),
                ));
            }
            Some(not_ok(message, fix))
        }
        Kind::Tasks => {
            if defined_in(&recorded.tasks, "tasks") {
                return None;
            }
            let ty = type_in(text, r"impl\s+Task\s+for\s+(\w+)").unwrap_or_else(|| pascal(stem));
            Some(not_ok(
                format!("Wiring: task `tasks::{stem}` is not registered in Hooks::register_tasks"),
                format!("add: tasks.register(tasks::{stem}::{ty});"),
            ))
        }
        Kind::Controllers => {
            let suffix = format!("controllers/{stem}.rs");
            let nested = format!("/{suffix}");
            let routed = recorded
                .route_files
                .iter()
                .map(|file| file.replace('\\', "/"))
                .any(|file| file == suffix || file.ends_with(&nested))
                || app_rs.contains(&format!("controllers::{stem}::routes"));
            if routed {
                return None;
            }
            Some(not_ok(
                format!("Wiring: controller `controllers::{stem}` is not routed in Hooks::routes"),
                format!("add: .add_route(controllers::{stem}::routes())"),
            ))
        }
        _ => None,
    }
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
    if files.is_empty() {
        return vec![];
    }
    let Ok(mod_rs) = fs::read_to_string(dir.join("mod.rs")) else {
        return vec![make_check(
            CheckStatus::NotConfigure,
            format!("Wiring: src/{dir_name} has no mod.rs"),
            Some("its wiring is not checked".to_string()),
        )];
    };
    let app_rs = fs::read_to_string(src.join("app.rs")).unwrap_or_default();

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
            found.extend(runtime_problem(kind, stem, &text, recorded, &app_rs));
        }
        if kind == Kind::Mailers && !mailer_is_referenced(&src, path, stem) {
            found.push(make_check(
                CheckStatus::NotConfigure,
                format!("Wiring: mailer `mailers::{stem}` is never referenced outside its module"),
                None,
            ));
        }
    }

    if found.is_empty() {
        vec![make_check(
            CheckStatus::Ok,
            format!(
                "Wiring: {dir_name}: {}, all {}",
                plural(files.len()),
                kind.done()
            ),
            None,
        )]
    } else {
        found
    }
}

/// Calls the app's hooks with the recorder installed.
async fn record_hooks<H: Hooks>(ctx: &AppContext) -> (Recorded, Vec<Check>) {
    RECORDER
        .scope(RefCell::new(Recorded::default()), async {
            let mut notes = Vec::new();
            // `Queue::empty()` has no provider: registering is a no-op, so no
            // Redis or database connection is opened.
            if let Err(err) = H::connect_workers(ctx, &Queue::empty()).await {
                record(|recorded| recorded.workers_unknown = true);
                notes.push(make_check(
                    CheckStatus::NotConfigure,
                    "Wiring: could not run Hooks::connect_workers".to_string(),
                    Some(format!("worker registration is not verified: {err}")),
                ));
            }
            H::jobs(&mut Jobs::new());
            H::register_tasks(&mut Tasks::default());
            drop(H::routes(ctx));
            (RECORDER.with(RefCell::take), notes)
        })
        .await
}

pub async fn check<H: Hooks>(ctx: &AppContext, root: &Path) -> Result<Vec<Check>> {
    if !root.join("src").is_dir() {
        return Ok(vec![make_check(
            CheckStatus::NotConfigure,
            "Wiring: no src/ directory here".to_string(),
            Some("run `cargo loco doctor --wiring` from the app root".to_string()),
        )]);
    }
    let (mut recorded, notes) = record_hooks::<H>(ctx).await;
    recorded.workers_optional = !matches!(
        ctx.config.workers.mode,
        crate::config::WorkerMode::BackgroundQueue
    );
    let mut checks: Vec<Check> = Kind::ALL
        .iter()
        .flat_map(|kind| check_kind(*kind, root, Some(&recorded)))
        .collect();
    checks.extend(notes);
    Ok(checks)
}

#[cfg(test)]
mod tests {
    use tree_fs::{Tree, TreeBuilder};

    use super::*;
    use crate::controller::Routes;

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

    const WORKER: &str = "impl BackgroundWorker<Args> for DigestWorker {}";

    #[test]
    fn an_undeclared_file_is_not_ok_and_names_the_line_to_add() {
        let tree = app(&[
            ("src/lib.rs", "pub mod workers;\n"),
            ("src/workers/mod.rs", "pub mod digest;\n"),
            ("src/workers/digest.rs", WORKER),
            ("src/workers/report.rs", WORKER),
        ]);
        let checks = check_kind(Kind::Workers, &tree.root, None);
        assert_eq!(statuses(&checks), [&CheckStatus::NotOk]);
        assert!(checks[0]
            .message
            .contains("src/workers/report.rs is not declared in src/workers/mod.rs"));
        assert_eq!(
            checks[0].description.as_deref(),
            Some("add: pub mod report;")
        );
    }

    #[test]
    fn declared_files_are_ok() {
        let tree = app(&[
            ("src/lib.rs", "pub mod workers;\n"),
            (
                "src/workers/mod.rs",
                "pub mod digest;\nmod report;\npub(crate) mod z;\n",
            ),
            ("src/workers/digest.rs", ""),
            ("src/workers/report.rs", ""),
            ("src/workers/z.rs", ""),
        ]);
        let checks = check_kind(Kind::Workers, &tree.root, None);
        assert_eq!(statuses(&checks), [&CheckStatus::Ok]);
        assert_eq!(
            checks[0].message,
            "Wiring: workers: 3 files, all registered"
        );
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
        let tree = app(&[("src/lib.rs", "pub mod workers;\n"), ("src/workers.rs", "")]);
        let checks = check_kind(Kind::Workers, &tree.root, None);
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
            workers: vec!["myapp::workers::digest::Worker".to_string()],
            jobs: vec![],
            tasks: vec!["myapp::tasks::cleanup::Cleanup".to_string()],
            route_files: vec!["src/controllers/posts.rs".to_string()],
            workers_unknown: false,
            workers_optional: false,
        };
        let miss = |kind, stem, text: &str| runtime_problem(kind, stem, text, &recorded, "");
        assert!(miss(Kind::Workers, "digest", WORKER).is_none());
        assert!(miss(Kind::Tasks, "cleanup", "impl Task for Cleanup {}").is_none());
        assert!(miss(Kind::Controllers, "posts", "pub fn routes() {}").is_none());

        // `digest_v2` is a different module from `digest`.
        let v2 = miss(Kind::Workers, "digest_v2", WORKER).expect("not registered");
        assert!(v2
            .message
            .contains("is not registered in Hooks::connect_workers"));
        assert_eq!(
            v2.description.as_deref(),
            Some(
                "add: queue.register(crate::workers::digest_v2::DigestWorker::build(ctx)).await?;"
            )
        );
        let task = miss(Kind::Tasks, "report", "impl Task for Report {}").expect("not registered");
        assert_eq!(
            task.description.as_deref(),
            Some("add: tasks.register(tasks::report::Report);")
        );
        let page = miss(Kind::Controllers, "pages", "pub fn routes() {}").expect("not routed");
        assert_eq!(
            page.description.as_deref(),
            Some("add: .add_route(controllers::pages::routes())")
        );
        // A helper module that is no worker/task/controller is left alone.
        assert!(miss(Kind::Workers, "helpers", "pub fn retry() {}").is_none());
        assert!(miss(Kind::Controllers, "shared", "pub fn render() {}").is_none());
    }

    #[test]
    fn markers_need_a_real_impl_not_a_mention() {
        let recorded = Recorded::default();
        let miss = |kind, text: &str| runtime_problem(kind, "x", text, &recorded, "");
        // Mentioned in a comment or a use, not implemented.
        assert!(miss(Kind::Workers, "// BackgroundWorker<Args> for X").is_none());
        assert!(miss(Kind::Workers, "use loco_rs::bgworker::BackgroundWorker;").is_none());
        assert!(miss(Kind::Tasks, "// impl Task for X").is_none());
        assert!(miss(Kind::Controllers, "pub fn routes_for_tests() {}").is_none());
        // Generic impl blocks still count.
        assert!(miss(Kind::Workers, "impl<T> BackgroundWorker<T> for W<T> {}").is_some());
    }

    #[test]
    fn admin_controllers_do_not_route_controllers() {
        let recorded = Recorded {
            route_files: vec!["src/admin_controllers/posts.rs".to_string()],
            ..Recorded::default()
        };
        let text = "pub fn routes() {}";
        assert!(runtime_problem(Kind::Controllers, "posts", text, &recorded, "").is_some());
        let routed = Recorded {
            route_files: vec!["controllers/posts.rs".to_string()],
            ..Recorded::default()
        };
        assert!(runtime_problem(Kind::Controllers, "posts", text, &routed, "").is_none());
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
    fn an_unregistered_worker_is_a_warning_outside_background_queue_mode() {
        let recorded = Recorded {
            workers_optional: true,
            ..Recorded::default()
        };
        let check = runtime_problem(Kind::Workers, "digest", WORKER, &recorded, "")
            .expect("not registered");
        assert_eq!(check.status, CheckStatus::NotConfigure);
        assert!(check.valid());
    }

    #[test]
    fn a_controller_wired_by_hand_in_app_rs_counts_as_routed() {
        let recorded = Recorded::default();
        let app_rs = ".add_route(controllers::posts::routes())";
        assert!(
            runtime_problem(Kind::Controllers, "posts", "fn routes", &recorded, app_rs).is_none()
        );
    }

    #[test]
    fn a_job_is_checked_against_hooks_jobs() {
        let job = "impl Job for NotifyJob {\n    type Args = Post;\n}\n";
        let missing = runtime_problem(Kind::Jobs, "notify_job", job, &Recorded::default(), "")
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
        assert!(runtime_problem(Kind::Jobs, "notify_job", job, &recorded, "").is_none());
        assert!(runtime_problem(Kind::Jobs, "helpers", "fn helper() {}", &recorded, "").is_none());
    }

    #[test]
    fn unknown_workers_are_not_reported_as_unregistered() {
        let recorded = Recorded {
            workers_unknown: true,
            ..Recorded::default()
        };
        assert!(runtime_problem(Kind::Workers, "digest", WORKER, &recorded, "").is_none());
    }

    #[test]
    fn a_full_pass_reports_the_failures_and_a_green_line_for_the_rest() {
        let tree = app(&[
            ("src/lib.rs", "pub mod controllers;\npub mod workers;\n"),
            ("src/controllers/mod.rs", "pub mod posts;\n"),
            ("src/controllers/posts.rs", "pub fn routes() {}"),
            ("src/workers/mod.rs", "pub mod digest;\npub mod mail;\n"),
            ("src/workers/digest.rs", WORKER),
            (
                "src/workers/mail.rs",
                "impl BackgroundWorker<Args> for MailWorker {}",
            ),
        ]);
        let recorded = Recorded {
            workers: vec!["myapp::workers::mail::MailWorker".to_string()],
            route_files: vec!["src/controllers/posts.rs".to_string()],
            ..Recorded::default()
        };
        let ctl = check_kind(Kind::Controllers, &tree.root, Some(&recorded));
        assert_eq!(ctl[0].message, "Wiring: controllers: 1 file, all routed");
        let workers = check_kind(Kind::Workers, &tree.root, Some(&recorded));
        assert_eq!(workers.len(), 1);
        assert!(workers[0].message.contains("workers::digest::DigestWorker"));
        assert!(!workers[0].valid());
    }

    #[test]
    fn the_recorder_records_inside_its_scope_only() {
        // Outside any scope: nothing to observe, and it must not panic.
        let _ = Routes::new();
        assert!(RECORDER.try_with(|_| ()).is_err());

        let recorded = RECORDER.sync_scope(RefCell::new(Recorded::default()), || {
            let _ = Routes::new();
            let _ = Routes::at("api");
            crate::doctor::record_worker("app::workers::w::W");
            crate::doctor::record_task("app::tasks::t::T");
            RECORDER.with(RefCell::take)
        });
        assert_eq!(recorded.route_files.len(), 2);
        assert!(
            recorded.route_files[0]
                .replace('\\', "/")
                .ends_with("doctor/wiring.rs"),
            "{:?}",
            recorded.route_files
        );
        assert_eq!(recorded.workers, ["app::workers::w::W"]);
        assert_eq!(recorded.tasks, ["app::tasks::t::T"]);
    }

    #[tokio::test]
    async fn queue_and_tasks_register_record_what_they_are_given() {
        use crate::{
            task::{Task, TaskInfo, Vars},
            tests_cfg,
        };

        struct ProbeWorker;
        #[async_trait::async_trait]
        impl crate::bgworker::BackgroundWorker<i32> for ProbeWorker {
            fn build(_ctx: &AppContext) -> Self {
                Self
            }
            async fn perform(&self, _args: i32) -> Result<()> {
                Ok(())
            }
        }

        struct ProbeTask;
        #[async_trait::async_trait]
        impl Task for ProbeTask {
            fn task(&self) -> TaskInfo {
                TaskInfo {
                    name: "probe".to_string(),
                    detail: String::new(),
                }
            }
            async fn run(&self, _ctx: &AppContext, _vars: &Vars) -> Result<()> {
                Ok(())
            }
        }

        let ctx = tests_cfg::app::get_app_context().await;
        let recorded = RECORDER
            .scope(RefCell::new(Recorded::default()), async {
                Queue::empty()
                    .register(<ProbeWorker as crate::bgworker::BackgroundWorker<i32>>::build(&ctx))
                    .await
                    .unwrap();
                Tasks::default().register(ProbeTask);
                RECORDER.with(RefCell::take)
            })
            .await;
        assert!(
            recorded.workers[0].ends_with("ProbeWorker"),
            "{:?}",
            recorded.workers
        );
        assert!(
            recorded.tasks[0].ends_with("ProbeTask"),
            "{:?}",
            recorded.tasks
        );

        // Outside the scope the same calls leave nothing behind.
        Queue::empty()
            .register(<ProbeWorker as crate::bgworker::BackgroundWorker<i32>>::build(&ctx))
            .await
            .unwrap();
        Tasks::default().register(ProbeTask);
        assert!(RECORDER.try_with(|_| ()).is_err());
    }

    #[cfg(loco_db)]
    #[tokio::test]
    async fn the_hooks_are_called_to_see_what_they_register() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let (recorded, notes) = record_hooks::<crate::tests_cfg::db::AppHook>(&ctx).await;
        assert!(notes.is_empty());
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
    #[tokio::test]
    async fn without_a_src_directory_it_asks_for_the_app_root() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let tree = app(&[("README.md", "")]);
        let checks = check::<crate::tests_cfg::db::AppHook>(&ctx, &tree.root)
            .await
            .unwrap();
        assert_eq!(statuses(&checks), [&CheckStatus::NotConfigure]);
        assert!(checks[0].valid());
    }
}
