//! Builds and tests `examples/golden_blog`, the app that shows how a Loco app
//! is written. It is expected to fail until the framework supports every line
//! of it, so it is ignored by default; run it with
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
