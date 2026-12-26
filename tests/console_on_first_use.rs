//! `console`, `eval` and `runner` in a program built without them: the app is
//! built again with the `console` feature, and that program takes over.
//!
//! Runs `examples/orm_blog`. The tests take turns, since they all build the one
//! program in its target folder.
#![cfg(unix)]

use std::{
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde_json::Value;

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/orm_blog")
}

fn real_cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())
}

/// The app built without the console, and a folder of its own.
struct App {
    program: PathBuf,
    dir: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl App {
    fn without_console(extra: &[&str]) -> Self {
        static TURN: Mutex<()> = Mutex::new(());
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let mut cargo = Command::new(real_cargo());
        // What `cargo test` sets for this package would have dependencies built again.
        for (name, _) in std::env::vars_os() {
            let text = name.to_string_lossy();
            if text.starts_with("CARGO_PKG_") || text.starts_with("CARGO_MANIFEST_") {
                cargo.env_remove(&name);
            }
        }
        let status = cargo
            .args(["build", "--bin", "orm_blog-cli", "--manifest-path"])
            .arg(example().join("Cargo.toml"))
            .args(extra)
            .status()
            .expect("run cargo build");
        assert!(status.success(), "building examples/orm_blog failed");
        let dir = std::env::temp_dir().join(format!("loco-first-use-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self {
            program: std::env::var_os("CARGO_TARGET_DIR")
                .map_or_else(|| example().join("target"), PathBuf::from)
                .join("debug/orm_blog-cli"),
            dir,
            _turn: turn,
        }
    }

    /// A `cargo` that writes down each call and then runs `script`, where
    /// `$REAL` is the real one.
    fn cargo(&self, script: &str) -> PathBuf {
        let path = self.dir.join("cargo");
        let script = format!(
            "#!/bin/sh\necho \"$@\" >> {}\nREAL='{}'\n{script}\n",
            self.calls().display(),
            real_cargo()
        );
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn calls(&self) -> PathBuf {
        self.dir.join("calls")
    }

    /// How many builds the `cargo` above was asked for.
    fn builds(&self) -> usize {
        std::fs::read_to_string(self.calls())
            .unwrap_or_default()
            .lines()
            .filter(|call| call.starts_with("build "))
            .count()
    }

    fn run(&self, program: &Path, cargo: Option<&Path>, args: &[&str], input: &str) -> Output {
        let mut command = Command::new(program);
        if let Some(cargo) = cargo {
            command.env("CARGO", cargo);
        }
        let mut child = command
            .args(args)
            .current_dir(example())
            .env("LOCO_ENV", "test")
            .env(
                "ORM_PG_URL",
                format!("sqlite://{}/app.sqlite?mode=rwc", self.dir.display()),
            )
            .env_remove("LOCO_MASTER_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run the app");
        // The command may end before it has read everything.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        child.wait_with_output().unwrap()
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The `error` of a command that has to fail as `code`, having printed that alone.
fn error(out: &Output, code: &str) -> Value {
    let value: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("stdout is not one object ({e}): {}", stderr(out)));
    assert_eq!(value["ok"], false, "{value}");
    assert_eq!(value["error"]["code"], code, "{value}");
    value["error"].clone()
}

#[test]
fn the_new_program_takes_over() {
    let app = App::without_console(&[]);
    let cargo = app.cargo("exec \"$REAL\" \"$@\"");
    let out = app.run(
        &app.program,
        Some(&cargo),
        &["eval", "20 + 1", "--json"],
        "",
    );
    let value: Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", stderr(&out)));
    assert_eq!(value["value"], 21, "{value}");
    assert_eq!(app.builds(), 1);

    // The program in the target folder has the console now, and builds nothing.
    let out = app.run(&app.program, Some(&cargo), &["eval", "20 + 1"], "");
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(app.builds(), 1);
}

#[test]
fn input_and_exit_status_go_through() {
    let app = App::without_console(&[]);
    let out = app.run(&app.program, None, &["console"], "20 + 1\n");
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("21"),
        "{}",
        stderr(&out)
    );
    drop(app);

    let app = App::without_console(&[]);
    let out = app.run(&app.program, None, &["eval", "nothing_here", "--json"], "");
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    drop(app);

    // Not a command line of the console's: refused before anything is built.
    let app = App::without_console(&[]);
    let cargo = app.cargo("exit 1");
    let out = app.run(&app.program, Some(&cargo), &["eval", "--nope"], "");
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(!app.calls().exists());
}

#[test]
fn a_build_that_fails_is_the_error() {
    let app = App::without_console(&[]);
    let cargo = app.cargo("[ \"$1\" = build ] && exit 101\nexec \"$REAL\" \"$@\"");
    let out = app.run(&app.program, Some(&cargo), &["eval", "1", "--json"], "");
    error(&out, "build_failed");
    assert_eq!(app.builds(), 1);
}

/// A build that says it worked and leaves the program as it was.
#[test]
fn it_gives_up_when_the_new_program_has_no_console_either() {
    let app = App::without_console(&[]);
    let cargo = app.cargo("[ \"$1\" = build ] && exit 0\nexec \"$REAL\" \"$@\"");
    let out = app.run(&app.program, Some(&cargo), &["eval", "1", "--json"], "");
    error(&out, "console_missing");
    assert_eq!(app.builds(), 3);
}

#[test]
fn an_app_without_the_feature_is_told_the_line_to_add() {
    let app = App::without_console(&[]);
    let cargo = app.cargo("\"$REAL\" \"$@\" | sed 's/\"console\":\\[\"loco-rs\\/console\"\\]//'");
    let out = app.run(&app.program, Some(&cargo), &["eval", "1", "--json"], "");
    let error = error(&out, "feature_off");
    let hint = error["hint"].as_str().unwrap();
    assert!(
        hint.contains("`console = [\"loco-rs/console\"]` under `[features]`"),
        "{hint}"
    );
    assert_eq!(app.builds(), 0);
}

/// On a server there is no cargo to ask and nothing to build from.
#[test]
fn a_program_away_from_its_sources_never_calls_cargo() {
    let app = App::without_console(&[]);
    let cargo = app.cargo("exit 1");
    let program = app.dir.join("orm_blog-cli");
    std::fs::copy(&app.program, &program).unwrap();
    let out = app.run(&program, Some(&cargo), &["eval", "1", "--json"], "");
    let error = error(&out, "feature_off");
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        error["hint"],
        "build it in with `cargo build --release --features console`"
    );
    assert!(!app.calls().exists());
}

/// Nor does a release, wherever it runs. Debug assertions are what tells it.
#[test]
fn a_release_never_calls_cargo() {
    let app = App::without_console(&[
        "--config",
        "profile.dev.package.loco-core.debug-assertions=false",
    ]);
    let cargo = app.cargo("exit 1");
    let out = app.run(&app.program, Some(&cargo), &["eval", "1", "--json"], "");
    error(&out, "feature_off");
    assert!(!app.calls().exists());
}
