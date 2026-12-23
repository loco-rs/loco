//! Builds and tests `examples/golden_blog`, the app that shows how a Loco app
//! is written. It is expected to fail until the framework supports every line
//! of it, so that test is ignored by default; run it with
//! `cargo test --test golden_blog -- --ignored`.

use std::{path::Path, process::Command};

#[test]
#[ignore = "golden"]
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
