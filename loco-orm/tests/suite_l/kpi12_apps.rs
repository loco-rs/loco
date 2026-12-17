//! KPI 12 app axis (A): each corpus app's whole step set, run through `corpus_diff.py` (the
//! Loco binary against the recorded ActiveRecord side), on SQLite and, when `ORM_PG_URL` is
//! set, on PostgreSQL. The test passes only when the diff reports no differences.
//!
//! The axis builds every corpus binary into the shared target directory, so it runs only when
//! `LOCO_ORM_KPI_APPS=1` (the KPI step at the end of a full verify); otherwise each test returns at
//! once. One `cargo build -p loco-orm-corpus --bins` builds all the apps before the first diff.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::Command;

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

fn diff(app: &str, pg: Option<&str>) {
    let mut cmd = Command::new("python3");
    cmd.arg("loco-orm-corpus/scripts/corpus_diff.py").arg(app);
    if let Some(url) = pg {
        cmd.args(["--pg", url]);
    }
    let out = cmd.current_dir(root()).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        !ar_side_missing(&text),
        "{app} {pg:?}: the ActiveRecord side produced no output for any step (ar: None). This is the \
         Ruby environment, not the ORM: install the gems with scripts/orm/bootstrap.sh.\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.status.success() && text.contains(" 0 differences"),
        "{app} {pg:?}: {text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The diffs are independent (corpus_diff.py uses a temp workdir and pid-named PostgreSQL databases per run), so up
/// to `KPI12_APPS_JOBS` (default 2) run at once. This test was 1277 s serial in verify 123, the
/// longest process of V3. `KPI12_APPS_JOBS=1` restores the serial order.
static RUNNING: std::sync::Mutex<usize> = std::sync::Mutex::new(0);
static FREED: std::sync::Condvar = std::sync::Condvar::new();

struct Slot;
impl Slot {
    fn take() -> Self {
        let jobs = std::env::var("KPI12_APPS_JOBS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|n| *n > 0)
            .unwrap_or(2);
        let mut n = RUNNING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while *n >= jobs {
            n = FREED
                .wait(n)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        *n += 1;
        Self
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        let mut n = RUNNING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *n -= 1;
        FREED.notify_one();
    }
}

fn app(name: &str, pg: bool) {
    if !enabled() {
        return;
    }
    build();
    let _slot = Slot::take();
    diff(name, None);
    // The bare server URL: corpus_diff.py makes pid-named databases of its own, and the
    // isolation schema of `pg_url()` would leak into the recorded registry keys.
    if pg && let Ok(url) = crate::common::pg_server_url() {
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

#[test]
fn app_throughx() {
    app("throughx", true);
}

#[test]
fn app_newsdesk() {
    app("newsdesk", true);
}

#[test]
fn app_newsroom() {
    app("newsroom", true);
}

#[test]
fn app_nullrel() {
    app("nullrel", true);
}

#[test]
fn app_observatory() {
    app("observatory", true);
}

#[test]
fn app_payments() {
    app("payments", true);
}

#[test]
fn app_payroll() {
    app("payroll", true);
}

#[test]
fn app_querylogs() {
    app("querylogs", true);
}

#[test]
fn app_recruiting() {
    app("recruiting", true);
}

#[test]
fn app_rentals() {
    app("rentals", true);
}

#[test]
fn app_reporting() {
    app("reporting", true);
}

#[test]
fn app_school() {
    app("school", true);
}

#[test]
fn app_secrets() {
    app("secrets", true);
}

#[test]
fn app_shapes() {
    app("shapes", true);
}

#[test]
fn app_statements() {
    app("statements", true);
}

#[test]
fn app_sti() {
    app("sti", true);
}

#[test]
fn app_stockroom() {
    app("stockroom", true);
}

#[test]
fn app_telemetry() {
    app("telemetry", true);
}

#[test]
fn app_ticketing() {
    app("ticketing", true);
}

#[test]
fn app_timekeeper() {
    app("timekeeper", true);
}

#[test]
fn app_touch() {
    app("touch", true);
}

#[test]
fn app_validations() {
    app("validations", true);
}

#[test]
fn app_vault() {
    app("vault", true);
}

#[test]
fn app_warehouse() {
    app("warehouse", true);
}

#[test]
fn app_datetimex() {
    app("datetimex", true);
}
