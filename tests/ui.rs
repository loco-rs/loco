//! Compile-fail tests for the `#[diagnostic::on_unimplemented]` messages on
//! Loco's public traits.
//!
//! The `.stderr` snapshots depend on the exact rustc version, so these only
//! run when `LOCO_UI_TESTS=1` is set, and fail when the active rustc is not
//! the one the snapshots were generated with (`PINNED_RUSTC`). They also
//! depend on the features, because a message lists the types that would fit;
//! the one that names jobs of Loco's own is compared only with the features
//! that have them. Run and regenerate them with every feature on,
//! `LOCO_UI_TESTS=1 TRYBUILD=overwrite cargo test --all-features --test ui`,
//! and update `PINNED_RUSTC` to the `rustc --version` that produced them.

/// `rustc --version` the `.stderr` snapshots were generated with.
const PINNED_RUSTC: &str = "rustc 1.100.0 (0ef1bc386 2026-11-09)";

/// Whether the jobs that `job_not_implemented.stderr` lists are compiled in.
const JOBS_OF_LOCO: bool = cfg!(all(feature = "mailer", feature = "notifications"));

fn rustc_version() -> String {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let version = std::process::Command::new(rustc)
        .arg("--version")
        .output()
        .unwrap();
    String::from_utf8_lossy(&version.stdout).trim().to_string()
}

#[test]
fn ui() {
    if std::env::var("LOCO_UI_TESTS").as_deref() != Ok("1") {
        eprintln!("skipping UI tests; set LOCO_UI_TESTS=1 to run them");
        return;
    }
    assert_eq!(
        rustc_version(),
        PINNED_RUSTC,
        "the snapshots are those of another rustc: run them with `cargo +1.100 test`"
    );
    // It opens the nightly features, which macros use to mark longer spans.
    assert!(
        std::env::var_os("RUSTC_BOOTSTRAP").is_none(),
        "the snapshots are those of a rustc without RUSTC_BOOTSTRAP: unset it"
    );
    let t = trybuild::TestCases::new();
    let mut cases: Vec<_> = std::fs::read_dir("tests/ui")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .filter(|path| JOBS_OF_LOCO || !path.ends_with("job_not_implemented.rs"))
        .collect();
    cases.sort();
    assert!(!cases.is_empty());
    for case in cases {
        t.compile_fail(case);
    }
}
