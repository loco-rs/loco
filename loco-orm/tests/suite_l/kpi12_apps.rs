//! KPI 12 app axis (A): every corpus app that has a `SPEC.md`, its whole step set run through
//! `corpus_diff.py` (the Loco binary against the recorded ActiveRecord side), on SQLite and, when
//! the PostgreSQL server is reachable, on PostgreSQL. A run passes when the diff exits 0 and reports
//! no differences. A run in `KNOWN_FAILING` must still differ; when it starts to pass the test fails
//! (XPASS) so the entry is removed in the same change as the fix.
//!
//! The axis builds every corpus binary into the shared target directory, so it runs only when
//! `LOCO_ORM_KPI_APPS=1` (the KPI step at the end of a full verify); otherwise each test returns at
//! once. One `cargo build -p loco-orm-corpus --bins` builds all the apps before the first diff.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Whether the app axis runs in this process (`LOCO_ORM_KPI_APPS=1`).
fn enabled() -> bool {
    std::env::var("LOCO_ORM_KPI_APPS").is_ok_and(|v| v == "1")
}

/// Builds all the corpus apps with one cargo command, once per process.
fn build() {
    static BUILT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let ok = *BUILT.get_or_init(|| {
        Command::new("cargo")
            .args(["build", "-q", "-p", "loco-orm-corpus", "--bins"])
            .current_dir(root())
            .status()
            .is_ok_and(|s| s.success())
    });
    assert!(ok, "cargo build -p loco-orm-corpus --bins failed");
}

/// Why a run did not pass.
enum Failure {
    /// The ActiveRecord side ran nothing: the Ruby environment, never an ORM difference.
    Environment(String),
    /// The diff reported differences (or crashed).
    Differs(String),
}

/// Every DIFF line has `ar:   None`: the ActiveRecord side ran nothing, which is a Ruby environment
/// problem (gems missing), not an ORM difference.
fn ar_side_missing(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    let mut diffs = 0;
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("DIFF ") && !l.starts_with("DIFF table ") {
            diffs += 1;
            if lines.get(i + 2).is_none_or(|a| a.trim() != "ar:   None") {
                return false;
            }
        }
    }
    diffs > 0
}

fn diff(app: &str, pg: Option<&str>) -> Result<(), Failure> {
    let mut cmd = Command::new("python3");
    cmd.arg("loco-orm-corpus/scripts/corpus_diff.py").arg(app);
    if let Some(url) = pg {
        cmd.args(["--pg", url]);
    }
    let out = cmd.current_dir(root()).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    if ar_side_missing(&text) {
        return Err(Failure::Environment(format!(
            "the ActiveRecord side produced no output for any step (ar: None). This is the Ruby \
             environment, not the ORM: install the gems with scripts/orm/bootstrap.sh.\n{err}"
        )));
    }
    if out.status.success() && text.contains(" 0 differences") {
        Ok(())
    } else {
        Err(Failure::Differs(format!("{text}{err}")))
    }
}

/// Runs that differ from ActiveRecord today, each with the reason (verify 163). `dialect` is
/// `sqlite` or `pg`. The test fails when one of these passes, so the entry goes with the fix.
const KNOWN_FAILING: &[(&str, &str, &str)] = &[
    ("arrayjson", "pg", "a JSON path on a `json` column is emitted with `jsonb_extract_path` (42883)"),
    ("geodata", "pg", "GD05 on: same as arrayjson (`jsonb_extract_path(json, unknown)`); CORE is landing the jsonb cast"),
    ("trial_xj", "sqlite", "T13 `update_all` without `no_touch` leaves `updated_at` where ActiveRecord's reference stamps it (table issues, row 3)"),
    ("trial_xj", "pg", "T13 `update_all` without `no_touch` leaves `updated_at` where ActiveRecord's reference stamps it (table issues, row 3)"),
    ("callbackscope", "sqlite", "C11 `new_record?` read inside a callback: loco false, ActiveRecord true"),
    ("callbackscope", "pg", "C11 `new_record?` read inside a callback: loco false, ActiveRecord true"),
    ("errorsapi", "sqlite", "E05 a different set of validations runs (loco: email blank; ActiveRecord: handle, name, role)"),
    ("errorsapi", "pg", "E05 a different set of validations runs (loco: email blank; ActiveRecord: handle, name, role)"),
    ("shards", "sqlite", "H08 the error message has a `configuration: ` prefix ActiveRecord does not have"),
    ("shards", "pg", "H08 the error message has a `configuration: ` prefix ActiveRecord does not have"),
];

fn known_failing(app: &str, dialect: &str) -> Option<&'static str> {
    KNOWN_FAILING
        .iter()
        .find(|(a, d, _)| *a == app && *d == dialect)
        .map(|(_, _, why)| *why)
}

/// Every corpus app with a `SPEC.md`, sorted.
fn corpus_apps() -> Vec<String> {
    let dir = root().join("loco-orm-corpus/apps");
    let mut apps: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().join("SPEC.md").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    apps.sort();
    apps
}

/// The diffs are independent (corpus_diff.py uses a temp workdir and pid-named PostgreSQL databases
/// per run), so up to `KPI12_APPS_JOBS` (default 2) run at once; `KPI12_APPS_JOBS=1` is serial.
fn jobs() -> usize {
    std::env::var("KPI12_APPS_JOBS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(2)
}

#[test]
fn every_corpus_app() {
    if !enabled() {
        return;
    }
    let apps = corpus_apps();
    assert!(
        apps.len() >= 100,
        "found only {} corpus apps with a SPEC.md; is loco-orm-corpus/apps missing?",
        apps.len()
    );
    // Named explicitly: these two once failed to build (hidden framework items) and must stay in the gate.
    for must in ["callbacksx3", "sqllog"] {
        assert!(
            apps.iter().any(|a| a == must),
            "{must} is missing from the corpus apps with a SPEC.md"
        );
    }
    for (app, dialect, _) in KNOWN_FAILING {
        assert!(
            apps.iter().any(|a| a == app) && matches!(*dialect, "sqlite" | "pg"),
            "KNOWN_FAILING names {app}/{dialect}, which is not a corpus app with a SPEC.md and a dialect"
        );
    }
    build();
    // The bare server URL: corpus_diff.py makes pid-named databases of its own, and the
    // isolation schema of `pg_url()` would leak into the recorded registry keys.
    let pg_url = crate::common::pg_server_url().ok();
    // No silent skip: a gate that quietly drops the pg axis is not the gate.
    assert!(
        pg_url.is_some() || std::env::var("LOCO_ORM_KPI_APPS_SQLITE_ONLY").is_ok_and(|v| v == "1"),
        "LOCO_ORM_KPI_APPS=1 needs ORM_PG_URL (the pg axis); set LOCO_ORM_KPI_APPS_SQLITE_ONLY=1 to run sqlite only on purpose"
    );
    let mut runs: Vec<(&str, &'static str, Option<&str>)> = Vec::new();
    for app in &apps {
        runs.push((app, "sqlite", None));
        if let Some(url) = pg_url.as_deref() {
            runs.push((app, "pg", Some(url)));
        }
    }
    let next = AtomicUsize::new(0);
    let problems = std::sync::Mutex::new(Vec::<String>::new());
    let known_still_failing = AtomicUsize::new(0);
    let xpass = AtomicUsize::new(0);
    let retried = std::sync::Mutex::new(Vec::<String>::new());
    std::thread::scope(|scope| {
        for _ in 0..jobs() {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(&(app, dialect, url)) = runs.get(i) else {
                    break;
                };
                let known = known_failing(app, dialect);
                // A run that differs unexpectedly is repeated once: asyncx2 B03 reads `pending?` on a query
                // running in the background, which a loaded machine can answer differently.
                let mut result = diff(app, url);
                if known.is_none() && matches!(result, Err(Failure::Differs(_))) {
                    let first = match &result {
                        Err(Failure::Differs(t)) => t.lines().next().unwrap_or("").to_string(),
                        _ => String::new(),
                    };
                    result = diff(app, url);
                    retried
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(format!(
                            "{app} {dialect}: differed once ({first}); second run {}",
                            if result.is_ok() { "matched" } else { "differed too" }
                        ));
                }
                let note = match (result, known) {
                    (Ok(()), None) => continue,
                    (Ok(()), Some(why)) => {
                        xpass.fetch_add(1, Ordering::SeqCst);
                        format!(
                        "XPASS {app} {dialect}: now matches ActiveRecord; remove it from KNOWN_FAILING ({why})"
                        )
                    }
                    (Err(Failure::Differs(_)), Some(_)) => {
                        known_still_failing.fetch_add(1, Ordering::SeqCst);
                        continue;
                    }
                    (Err(Failure::Differs(text)), None) => format!("{app} {dialect}: {text}"),
                    (Err(Failure::Environment(text)), _) => format!("{app} {dialect}: {text}"),
                };
                problems
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(note);
            });
        }
    });
    let mut problems = problems.into_inner().unwrap_or_default();
    problems.sort();
    let mut retried = retried.into_inner().unwrap_or_default();
    retried.sort();
    for r in &retried {
        eprintln!("kpi12_apps: RETRIED {r}");
    }
    eprintln!(
        "kpi12_apps: dialects {}; {} apps, {} runs, {} known-failing still failing, {} retried, {} XPASS",
        if pg_url.is_some() { "sqlite+pg" } else { "sqlite only" },
        apps.len(),
        runs.len(),
        known_still_failing.load(Ordering::SeqCst),
        retried.len(),
        xpass.load(Ordering::SeqCst)
    );
    assert!(
        problems.is_empty(),
        "{} of {} runs need attention:\n{}",
        problems.len(),
        runs.len(),
        problems.join("\n")
    );
}
