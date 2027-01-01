//! `scripts/gate.sh` says "pass" only when every command it names ran and
//! every test in it did. These run the script in a scratch repository with
//! stand-ins for cargo, `PostgreSQL` and redis, and read what it called.
#![cfg(unix)] // `gate.sh` is a shell script

use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CI: &str = ".github/workflows/loco-rs-ci.yml";
const LINT_FUTURE: &str = ".github/workflows/lint-future.yml";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask is one level below the root")
        .to_path_buf()
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// A fresh clone of a repository shaped like this one, with a `bin` directory of
/// stand-ins that comes first on `PATH`.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("gate-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        for dir in [
            "bin",
            "repo/scripts",
            "repo/.github/workflows",
            "repo/loco-new",
            "repo/loco-gen",
            "repo/examples/one",
            "repo/examples/two",
            "repo/tests/golden/three",
        ] {
            std::fs::create_dir_all(root.join(dir)).expect("create the scratch repository");
        }
        for app in ["examples/one", "examples/two", "tests/golden/three"] {
            std::fs::write(root.join("repo").join(app).join("Cargo.toml"), "").expect("write");
        }
        for file in ["scripts/gate.sh", CI] {
            std::fs::copy(repo().join(file), root.join("repo").join(file)).expect("copy");
        }
        let scratch = Self { root };
        // Each call is one line: the settings the test suites read, then the arguments.
        scratch.stub(
            "cargo",
            r#"echo "[pg=${ORM_PG_URL:-} server=${LOCO_TEST_POSTGRES_URL:-} dialect=${ORM_DIALECT:-} insta=${INSTA_UPDATE:-} stack=${RUST_MIN_STACK:-}] $(basename "$PWD"): cargo $*" >>"$CALLS"
if [ -n "${SAY:-}" ]; then echo "$SAY"; fi
if [ -n "${FAIL_ON:-}" ]; then case "$*" in *"$FAIL_ON"*) exit 1 ;; esac; fi"#,
        );
        scratch.stub("pg_isready", "exit 0");
        scratch.stub(
            "psql",
            r#"case "$*" in *CREATE*) echo "$*" ;; *) echo t ;; esac"#,
        );
        scratch.stub("redis-cli", "exit 0");
        scratch.stub("docker", "exit 1");
        scratch
    }

    fn stub(&self, name: &str, body: &str) {
        let path = self.root.join("bin").join(name);
        std::fs::write(&path, format!("#!/usr/bin/env bash\n{body}\n")).expect("write a stand-in");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }

    fn gate(&self, args: &[&str], env: &[(&str, &str)]) -> Run {
        let calls = self.root.join("calls");
        let _ = std::fs::remove_file(&calls);
        let path = format!(
            "{}:{}",
            self.root.join("bin").display(),
            std::env::var("PATH").expect("PATH")
        );
        let mut command = Command::new("bash");
        command.arg("scripts/gate.sh").args(args);
        command.current_dir(self.root.join("repo"));
        for name in [
            "ORM_PG_URL",
            "ORM_PG18_URL",
            "LOCO_TEST_POSTGRES_URL",
            "CARGO_TARGET_DIR",
            "GATE_LOG_DIR",
            "GATE_SKIP",
            "GATE_WITHOUT_PG18",
            "GATE_SEMVER_BASELINE",
            "GATE_SEMVER_RELEASE",
            "RUST_MIN_STACK",
        ] {
            command.env_remove(name);
        }
        let output = command
            .env("PATH", path)
            .env("CALLS", &calls)
            .env("GATE_MIN_FREE_GB", "0")
            .envs(env.iter().copied())
            .output()
            .expect("run the gate");
        Run {
            calls: std::fs::read_to_string(&calls)
                .unwrap_or_default()
                .lines()
                .map(ToString::to_string)
                .collect(),
            output,
        }
    }

    /// The log of a stage's last run.
    fn log(&self, stage: &str) -> String {
        let runs = self.root.join("repo/target/gate");
        let mut logs: Vec<PathBuf> = std::fs::read_dir(&runs)
            .expect("the gate wrote logs")
            .map(|e| e.expect("entry").path().join(format!("{stage}.log")))
            .filter(|p| p.exists())
            .collect();
        logs.sort();
        std::fs::read_to_string(logs.last().expect("a log of the stage")).expect("read the log")
    }
}

struct Run {
    calls: Vec<String>,
    output: Output,
}

impl Run {
    fn passed(&self) -> bool {
        self.output.status.success()
    }

    fn text(&self) -> String {
        format!(
            "{}{}\n{}",
            String::from_utf8_lossy(&self.output.stdout),
            String::from_utf8_lossy(&self.output.stderr),
            self.calls.join("\n")
        )
    }
}

#[test]
fn a_fresh_clone_has_no_target_directory() {
    let scratch = Scratch::new("fresh");
    let target = scratch.root.join("elsewhere/target");
    let target = target.to_str().expect("UTF-8");
    let run = scratch.gate(
        &["fmt"],
        &[("GATE_MIN_FREE_GB", "1"), ("CARGO_TARGET_DIR", target)],
    );
    assert!(run.passed(), "{}", run.text());
    assert!(
        run.output.stderr.is_empty(),
        "the disk check reads a number: {}",
        run.text()
    );

    let run = scratch.gate(&["fmt"], &[("GATE_MIN_FREE_GB", "99999999")]);
    assert_eq!(run.output.status.code(), Some(3), "{}", run.text());
}

#[test]
fn a_failure_hides_none_of_the_commands_after_it() {
    let scratch = Scratch::new("failure");
    for stage in ["fmt", "tests", "conformance", "clippy", "examples"] {
        let all = scratch.gate(&[stage], &[]);
        assert!(all.passed(), "{stage}: {}", all.text());
        assert!(all.calls.len() > 1, "{stage}: {}", all.text());

        // Every command fails, and every one was still run.
        let run = scratch.gate(&[stage], &[("FAIL_ON", " ")]);
        assert!(!run.passed(), "{stage}: {}", run.text());
        assert_eq!(run.calls, all.calls, "{stage}");
        let log = scratch.log(stage);
        let (_, reasons) = log
            .split_once("== failed in this stage:")
            .expect("the log ends with what failed");
        assert_eq!(
            reasons.matches("cargo ").count(),
            all.calls.len(),
            "{reasons}"
        );
    }
    // One failure in the middle is enough, wherever it is.
    let run = scratch.gate(&["tests"], &[("FAIL_ON", "arbitrary_precision")]);
    assert!(!run.passed(), "{}", run.text());
}

#[test]
fn every_test_run_goes_on_after_a_failing_binary() {
    let run = Scratch::new("no-fail-fast").gate(&[], &[]);
    let tests: Vec<_> = run
        .calls
        .iter()
        .filter(|c| c.contains("cargo test"))
        .collect();
    assert!(tests.len() > 5, "{}", run.text());
    for call in tests {
        assert!(call.contains("--no-fail-fast"), "{call}");
        assert!(call.contains("--show-output"), "{call}");
    }
}

#[test]
fn the_postgres_half_runs() {
    let scratch = Scratch::new("postgres");
    let run = scratch.gate(&["tests", "conformance"], &[]);
    assert!(run.passed(), "{}", run.text());
    // Each stage has a database of its own, next to the one it was given.
    for stage in ["tests", "conformance"] {
        let database = format!("orm_test_gate_{stage}");
        assert!(
            run.calls.iter().any(|c| c.contains(&format!(
                "pg=postgres://orm:orm@localhost:5432/{database} server=postgres://orm:orm@localhost:5432 "
            ))),
            "{}",
            run.text()
        );
        assert!(
            scratch
                .log(stage)
                .contains(&format!("CREATE DATABASE \"{database}\"")),
            "{}",
            scratch.log(stage)
        );
    }
    for call in &run.calls {
        assert!(call.contains("_gate_"), "{call}");
        assert!(call.contains("insta=no"), "{call}");
    }
    for dialect in ["sqlite", "postgres"] {
        assert!(
            run.calls
                .iter()
                .any(|c| c.contains(&format!("dialect={dialect} "))
                    && c.contains("loco-orm-conformance ")),
            "the ported tests on {dialect}: {}",
            run.text()
        );
    }

    // A server that does not answer, and a role that cannot create databases.
    let elsewhere = [("ORM_PG_URL", "postgres://a:b@nowhere:1/c")];
    scratch.stub("pg_isready", "exit 2");
    assert!(!scratch.gate(&["tests"], &elsewhere).passed());
    assert!(scratch.log("tests").contains("nowhere:1"));
    scratch.stub("pg_isready", "exit 0");
    scratch.stub("psql", "echo f");
    assert!(!scratch.gate(&["tests"], &[]).passed());
    assert!(scratch.log("tests").contains("not a superuser"));
}

#[test]
fn a_test_that_skips_itself_fails_the_stage() {
    let scratch = Scratch::new("skipped");
    for said in [
        "skipping: ORM_PG_URL is not set",
        "skipping Postgres: ORM_PG_URL is not set",
        "skip postgres: ORM_PG_URL not set",
        "ORM_PG_URL not set: skipping the lock test",
        "callbacks_chain: ORM_PG_URL is not set; the Postgres run is skipped",
        "citext extension unavailable (no control file); skipped",
        "skipping UI tests; rustc does not match PINNED_RUSTC (rustc 1.0.0)",
        "oracle: `x::y` skipped: it needs the PostgreSQL 18 server; set ORM_PG18_URL",
    ] {
        let run = scratch.gate(&["tests"], &[("SAY", said)]);
        assert!(!run.passed(), "{said}");
        let log = scratch.log("tests");
        let (_, reasons) = log.split_once("== failed in this stage:").expect("reasons");
        assert!(reasons.contains(said), "{reasons}");
    }
    for said in [
        "test the_row_is_skipped ... ok",
        "    rows::the_row_is_skipped",
        "test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 2 filtered out",
    ] {
        let run = scratch.gate(&["tests"], &[("SAY", said)]);
        assert!(run.passed(), "{said}: {}", run.text());
    }
    // The PostgreSQL 18 server is the one thing a caller may do without, by name.
    let without = [
        (
            "SAY",
            "oracle: `x::y` skipped: it needs the PostgreSQL 18 server; set ORM_PG18_URL",
        ),
        ("GATE_WITHOUT_PG18", "1"),
    ];
    assert!(scratch.gate(&["conformance"], &without).passed());
}

/// Only what a test prints says that a test was skipped, not what is printed
/// by the commands before and after the tests.
#[test]
fn what_pnpm_skips_is_not_a_skipped_test() {
    let scratch = Scratch::new("pnpm");
    let frontend = scratch.root.join("repo/examples/two/frontend");
    std::fs::create_dir_all(&frontend).expect("create a frontend");
    std::fs::write(frontend.join("package.json"), "{}").expect("write");
    scratch.stub(
        "pnpm",
        "echo 'Lockfile is up to date, resolution step is skipped'",
    );
    let run = scratch.gate(&["examples"], &[]);
    assert!(scratch.log("examples").contains("resolution step"));
    assert!(run.passed(), "{}", scratch.log("examples"));
}

/// A test under a `cfg` no run turns on is never even compiled: the gate runs
/// the tests without a database and without the embedded assets as well.
#[test]
fn the_tests_all_features_leaves_out_run_too() {
    let run = Scratch::new("cfgs").gate(&["tests"], &[]);
    let reduced: Vec<BTreeSet<&str>> = run
        .calls
        .iter()
        .filter(|c| c.contains("--no-default-features"))
        .filter_map(|c| c.split_once("--features ")?.1.split(' ').next())
        .map(|list| list.split(',').collect())
        .collect();
    assert!(
        reduced.iter().any(|f| f.contains("sqlite")
            && f.contains("postgres")
            && !f.contains("embedded-assets")),
        "{}",
        run.text()
    );
    assert!(
        reduced
            .iter()
            .any(|f| !f.contains("sqlite") && !f.contains("postgres")),
        "{}",
        run.text()
    );
}

/// The apps get the stack an app's threads have, and all of them run.
#[test]
fn every_example_and_golden_app_is_tested() {
    let run = Scratch::new("apps").gate(&["examples", "golden"], &[]);
    for app in ["one", "two", "three"] {
        assert!(
            run.calls
                .iter()
                .any(|c| c.contains(&format!("stack=2097152] {app}: cargo test"))),
            "{app}: {}",
            run.text()
        );
    }
}

/// The `run:` line of a workflow that starts with `command`.
fn workflow_command(workflow: &str, command: &str) -> String {
    let text = read(workflow);
    let mut lines = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("run: "))
        .filter(|l| l.starts_with(command));
    let line = lines
        .next()
        .unwrap_or_else(|| panic!("{workflow} runs no `{command}`"));
    line.replace('\'', "")
}

#[test]
fn lints_and_docs_are_the_commands_of_ci() {
    let run = Scratch::new("ci").gate(&["clippy", "docs"], &[]);
    for (workflow, command) in [
        (CI, "cargo clippy --workspace"),
        (LINT_FUTURE, "cargo clippy --workspace"),
        (CI, "cargo doc --no-deps --all-features"),
        (CI, "cargo doc --no-deps -p loco-rs"),
    ] {
        let line = workflow_command(workflow, command);
        assert!(
            run.calls.iter().any(|c| c.ends_with(&format!(": {line}"))),
            "{workflow} runs `{line}`; the gate ran:\n{}",
            run.text()
        );
    }
    assert!(
        run.calls
            .iter()
            .any(|c| c.contains("cargo clippy --workspace --all-targets")),
        "the tests of every crate are linted: {}",
        run.text()
    );
}

#[test]
fn the_snippets_of_the_docs_and_of_the_skill_are_compiled() {
    let run = Scratch::new("snippets").gate(&["snippets"], &[]);
    let listed = Scratch::new("snippets-list").gate(&["--list"], &[]);
    assert!(listed.text().contains("snippets"), "{}", listed.text());
    for command in ["agent-skill-snippets", "docs-snippets"] {
        workflow_command(
            ".github/workflows/docs.yml",
            &format!("cargo run -p xtask -- {command}"),
        );
        assert!(
            run.calls
                .iter()
                .any(|c| c.ends_with(&format!("xtask -- {command}"))),
            "{command}: {}",
            run.text()
        );
    }
}

/// A feature list written down in the gate or in CI goes stale silently where
/// nothing builds it; each name in one exists in a package its command names
/// (`loco-rs` where it names none).
#[test]
fn the_features_named_exist() {
    let metadata = cargo_metadata::MetadataCommand::new()
        .manifest_path(repo().join("Cargo.toml"))
        .no_deps()
        .exec()
        .expect("cargo metadata");
    let has = |package: &str, feature: &str| {
        metadata
            .packages
            .iter()
            .any(|p| p.name.as_str() == package && p.features.contains_key(feature))
    };
    let run = Scratch::new("features").gate(&["tests", "hack"], &[]);
    let ci = read(CI);
    let lists = run
        .calls
        .iter()
        .map(String::as_str)
        .chain(ci.lines())
        .filter_map(|l| {
            let (before, after) = l.split_once("--features ")?;
            Some((l, before, after.split_whitespace().next()?))
        })
        .filter(|(_, _, list)| !list.contains('$') && !list.contains('/'));
    let mut seen = 0;
    for (line, before, list) in lists {
        let mut packages: Vec<&str> = before
            .split(" -p ")
            .skip(1)
            .filter_map(|rest| rest.split_whitespace().next())
            .collect();
        if packages.is_empty() {
            packages.push("loco-rs");
        }
        for feature in list.trim_matches('"').split(',') {
            assert!(
                packages.iter().any(|package| has(package, feature)),
                "no feature `{feature}` in {packages:?}: {line}"
            );
            seen += 1;
        }
    }
    assert!(seen > 10, "found only {seen} feature names");
}
