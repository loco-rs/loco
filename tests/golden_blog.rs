//! Builds and tests `examples/golden_blog`, the app that shows how a Loco app
//! is written. That builds an app of its own, so the test is ignored by default;
//! CI has a job for it. Run it with
//! `cargo test --test golden_blog -- --ignored`.

use std::{path::Path, process::Command};

#[test]
#[ignore = "builds a whole app, which takes minutes; the gate's `examples` stage tests that app"]
fn golden_blog_builds_and_passes() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/golden_blog/check.sh");
    let output = Command::new("bash")
        .arg(&script)
        .output()
        .expect("run examples/golden_blog/check.sh");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let summary = stdout.lines().last().unwrap_or("no output");
    assert!(output.status.success(), "golden_blog: {summary}");
}

#[test]
fn golden_blog_is_formatted() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/golden_blog/Cargo.toml");
    let output = Command::new(env!("CARGO"))
        .args(["fmt", "--check", "--manifest-path"])
        .arg(&manifest)
        .output()
        .expect("run cargo fmt");
    assert!(
        output.status.success(),
        "run `cargo fmt` in examples/golden_blog:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The example refuses what a new app refuses: a statement that never runs,
/// and a task outside the request's database.
#[test]
fn golden_blog_has_the_lints_of_a_new_app() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |path: &str| std::fs::read_to_string(root.join(path)).expect(path);
    assert_eq!(
        read("examples/golden_blog/clippy.toml"),
        read("loco-new/base_template/clippy.toml")
    );
    let lints = |path: &str| -> Vec<String> {
        read(path)
            .lines()
            .filter(|line| line.ends_with("= \"deny\""))
            .map(ToString::to_string)
            .collect()
    };
    let new_app = lints("loco-new/base_template/Cargo.toml.t");
    assert_eq!(new_app.len(), 2, "{new_app:?}");
    assert_eq!(lints("examples/golden_blog/Cargo.toml"), new_app);
}
