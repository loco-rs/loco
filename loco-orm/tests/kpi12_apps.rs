//! KPI 12 app axis (A): each corpus app's whole step set, run through `corpus_diff.py` (the
//! Loco binary against the recorded ActiveRecord side), on SQLite and, when `ORM_PG_URL` is
//! set, on PostgreSQL. The test passes only when the diff reports no differences.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn diff(app: &str, pg: Option<&str>) {
    let built = Command::new("cargo")
        .args(["build", "-q", "-p", "loco-orm-corpus", "--bin", app])
        .current_dir(root())
        .status()
        .unwrap();
    assert!(built.success(), "{app}: build failed");
    let mut cmd = Command::new("python3");
    cmd.arg("loco-orm-corpus/scripts/corpus_diff.py").arg(app);
    if let Some(url) = pg {
        cmd.args(["--pg", url]);
    }
    let out = cmd.current_dir(root()).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains(" 0 differences"),
        "{app} {pg:?}: {text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The apps share one build directory and one PostgreSQL server: one at a time.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn app(name: &str, pg: bool) {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    diff(name, None);
    if pg && let Ok(url) = std::env::var("ORM_PG_URL") {
        diff(name, Some(&url));
    }
}

#[test]
fn app_analytics() {
    app("analytics", true);
}

#[test]
fn app_booking() {
    app("booking", true);
}

#[test]
fn app_cms() {
    app("cms", true);
}

#[test]
fn app_commerce() {
    app("commerce", true);
}

#[test]
fn app_jobs() {
    app("jobs", true);
}

#[test]
fn app_ledger() {
    app("ledger", true);
}

#[test]
fn app_legacy() {
    app("legacy", true);
}

#[test]
fn app_messaging() {
    app("messaging", true);
}

#[test]
fn app_saas() {
    app("saas", true);
}

#[test]
fn app_social() {
    app("social", true);
}

#[test]
fn app_auction() {
    app("auction", true);
}

#[test]
fn app_auditlog() {
    app("auditlog", true);
}

#[test]
fn app_billing() {
    app("billing", true);
}

#[test]
fn app_clinic() {
    app("clinic", true);
}

#[test]
fn app_conference() {
    app("conference", true);
}

#[test]
fn app_fleet() {
    app("fleet", true);
}

#[test]
fn app_inventory() {
    app("inventory", true);
}

#[test]
fn app_library() {
    app("library", true);
}

#[test]
fn app_listings() {
    app("listings", true);
}

#[test]
fn app_lms() {
    app("lms", true);
}

#[test]
fn app_logistics() {
    app("logistics", true);
}

#[test]
fn app_medrecords() {
    app("medrecords", true);
}

#[test]
fn app_franchise() {
    app("franchise", true);
}

#[test]
fn app_catalog() {
    app("catalog", true);
}

#[test]
fn app_workflow() {
    app("workflow", true);
}

#[test]
fn app_migrations() {
    app("migrations", true);
}

#[test]
fn app_whereassoc() {
    app("whereassoc", true);
}

#[test]
fn app_findcreate() {
    app("findcreate", true);
}

#[test]
fn app_attrassign() {
    app("attrassign", true);
}
