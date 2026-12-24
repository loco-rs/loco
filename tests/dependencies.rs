//! What an application compiles of Loco's own tools.

use std::process::Command;

fn tree(args: &[&str]) -> Vec<String> {
    let out = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["tree", "--offline", "-p", "loco-rs", "--prefix", "none"])
        .args(["--no-default-features", "--features"])
        .arg("cli,console,sqlite,postgres,auth,mailer")
        .args(args)
        .output()
        .expect("run cargo tree");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|line| line.trim_end_matches(" (*)").to_string())
        .collect()
}

/// A second version, or a build dependency (compiled apart from the same crate in the app),
/// costs every clean build the whole engine again.
#[test]
fn an_app_compiles_each_template_and_script_engine_once() {
    let mut all = tree(&["-e", "normal,build"]);
    all.sort();
    all.dedup();
    for engine in ["tera ", "rhai "] {
        let found: Vec<_> = all.iter().filter(|line| line.starts_with(engine)).collect();
        assert_eq!(found.len(), 1, "{found:?}");
    }
    let build = tree(&["-e", "build", "--depth", "1"]);
    assert_eq!(build.len(), 1, "build dependencies of loco-rs: {build:?}");
}
