//! What an application compiles of Loco's own tools.

use std::{
    collections::{BTreeMap, BTreeSet},
    process::Command,
};

fn tree(args: &[&str]) -> Vec<String> {
    let out = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["tree", "--offline", "--prefix", "none"])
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
    let mut all = tree(&["-p", "loco-rs", "-e", "normal,build"]);
    all.sort();
    all.dedup();
    for engine in ["tera ", "rhai "] {
        let found: Vec<_> = all.iter().filter(|line| line.starts_with(engine)).collect();
        assert_eq!(found.len(), 1, "{found:?}");
    }
    // loco-rs, loco-core below it, and nothing else.
    let build = tree(&["-p", "loco-rs", "-e", "build", "--depth", "1"]);
    assert_eq!(build.len(), 1, "build dependencies of loco-rs: {build:?}");
    let build = tree(&["-p", "loco-core", "-e", "build", "--depth", "1"]);
    assert_eq!(build.len(), 1, "build dependencies: {build:?}");
}

/// `#[model]` names tables with the inflector, so it starts anew in every build of an app. With
/// a regular expression per rule, compiling the rules took most of the macro's first run.
#[test]
fn the_inflector_of_the_model_macro_has_no_dependencies() {
    let out = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["tree", "--offline", "-p", "loco-inflector"])
        .args(["-e", "normal", "--prefix", "none"])
        .output()
        .expect("run cargo tree");
    let tree = String::from_utf8_lossy(&out.stdout);
    assert_eq!(tree.lines().count(), 1, "{tree}");
}

/// Every package of a generated app with the features it is built with.
fn features(app: &str, edges: &str, also: &[&str]) -> BTreeMap<String, BTreeSet<String>> {
    let out = Command::new(env!("CARGO"))
        .current_dir(format!("{}/tests/golden/{app}", env!("CARGO_MANIFEST_DIR")))
        .args(["tree", "--locked", "-e", edges, "--prefix", "none"])
        .args(["-f", "{p}|{f}"])
        .args(also)
        .output()
        .expect("run cargo tree");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut found: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let line = line.trim_end_matches(" (*)");
        let Some((package, on)) = line.split_once('|') else {
            continue;
        };
        found
            .entry(package.to_string())
            .or_default()
            .insert(on.to_string());
    }
    found
}

/// A feature that only a test dependency turns on makes the first `cargo test` compile that
/// crate again, and with it every crate above it: loco-orm, the script engine, the web server.
/// Turn such a feature on in `loco-core`, as its `hyper` and `bitflags` dependencies do.
///
/// Only `loco-rs` differs, by its `testing` feature: it holds the test helpers and no more. The
/// framework is `loco-core`, which that feature must not reach.
#[test]
fn cargo_test_builds_the_crates_cargo_build_built() {
    for app in ["rest_api", "saas", "lightweight"] {
        let build = features(app, "normal,build", &[]);
        let test = features(app, "normal,build,dev", &[]);
        assert!(
            build
                .keys()
                .any(|package| package.starts_with("loco-core ")),
            "{app}: {build:#?}"
        );
        let changed: Vec<_> = build
            .iter()
            .filter(|(package, _)| !package.starts_with("loco-rs "))
            .filter(|(package, on)| test.get(*package) != Some(on))
            .map(|(package, on)| format!("{package}: {on:?}, in tests {:?}", test.get(package)))
            .collect();
        assert!(changed.is_empty(), "{app}: {changed:#?}");
    }
}

/// The same for the build that the first `cargo loco console` starts: it compiles what the
/// console adds, the crates that hold its code, and nothing else.
#[test]
fn the_console_build_shares_the_dependencies() {
    let console = ["loco-rs ", "loco-core ", "loco-orm ", "loco-orm-macros "];
    for app in ["rest_api", "saas"] {
        let build = features(app, "normal,build", &[]);
        let with = features(app, "normal,build", &["--features", "console"]);
        assert!(with.keys().any(|package| package.starts_with("rhai ")));
        let changed: Vec<_> = build
            .iter()
            .filter(|(package, _)| !package.starts_with(app))
            .filter(|(package, _)| !console.iter().any(|name| package.starts_with(name)))
            .filter(|(package, on)| !with.get(*package).is_some_and(|with| with.is_superset(on)))
            .map(|(package, on)| format!("{package}: {on:?}, with it {:?}", with.get(package)))
            .collect();
        assert!(changed.is_empty(), "{app}: {changed:#?}");
    }
}
