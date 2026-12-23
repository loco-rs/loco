//! The CLI output contract, checked against a real app binary.
//!
//! Builds `examples/orm_blog` and runs its `cargo loco` binary with piped
//! stdio (so never a terminal), checking for every command that:
//!
//! - under `--json` stdout is exactly one JSON object, with a boolean `ok`
//!   that agrees with the exit status;
//! - a failure is `{"ok":false,"error":{"code","message"[,"hint"]}}` with a
//!   snake_case code and an exit status of 1, 2, 3 or 4 as documented;
//! - nothing prompts: a command that needs a question answered exits 3;
//! - the commands that read state run for real; the ones that change state
//!   or never return are checked statically by the lib's `cli::tests`.
//!
//! Known exception, documented in `cli/schema.rs`: a task body's own
//! `println!` reaches stdout.
//!
//! The static half (a spec for every command, `--json`/`--yes` everywhere)
//! lives in `src/cli.rs` and runs with the lib tests.

use std::{
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::OnceLock,
};

use serde_json::Value;

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/orm_blog")
}

/// Builds the example once and returns the binary.
fn binary() -> &'static Path {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let status = Command::new(cargo)
            .args(["build", "--bin", "orm_blog-cli", "--manifest-path"])
            .arg(example().join("Cargo.toml"))
            .status()
            .expect("run cargo build");
        assert!(status.success(), "building examples/orm_blog failed");
        std::env::var_os("CARGO_TARGET_DIR")
            .map_or_else(|| example().join("target"), PathBuf::from)
            .join("debug/orm_blog-cli")
    })
}

/// A scratch folder per test run, so databases and credentials the app
/// writes never land in the repository.
fn scratch() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("loco-cli-contract-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    })
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .current_dir(scratch())
        .env("LOCO_ENV", "test")
        .env("LOCO_CONFIG_FOLDER", example().join("config"))
        .env_remove("LOCO_MASTER_KEY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("run the app")
}

/// The one JSON object on stdout, and the exit status.
fn json_run(args: &[&str]) -> (Value, i32) {
    let mut full = args.to_vec();
    full.push("--json");
    let out = run(&full);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let code = out.status.code().expect("exited by signal");
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(
        lines.len(),
        1,
        "`{}` must print exactly one JSON line on stdout, got:\n{stdout}\nstderr:\n{}",
        full.join(" "),
        String::from_utf8_lossy(&out.stderr)
    );
    let value: Value = serde_json::from_str(lines[0])
        .unwrap_or_else(|e| panic!("`{}`: stdout is not JSON ({e}): {stdout}", full.join(" ")));
    assert!(value.is_object(), "{value}");
    check_shape(&full.join(" "), &value, code);
    (value, code)
}

fn check_shape(command: &str, value: &Value, code: i32) {
    let ok = value["ok"]
        .as_bool()
        .unwrap_or_else(|| panic!("`{command}`: no boolean `ok` in {value}"));
    assert_eq!(ok, code == 0, "`{command}`: ok={ok} but exit status {code}");
    if ok {
        return;
    }
    assert!((1..=4).contains(&code), "`{command}`: exit status {code}");
    let error = &value["error"];
    let code_name = error["code"].as_str().unwrap_or_default();
    assert!(
        !code_name.is_empty()
            && code_name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
        "`{command}`: bad error code in {value}"
    );
    assert!(
        error["message"].as_str().is_some_and(|m| !m.is_empty()),
        "`{command}`: no message in {value}"
    );
    assert!(
        error.get("hint").is_none_or(Value::is_string),
        "`{command}`: hint must be a string: {value}"
    );
    let extra: Vec<&String> = error
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| !["code", "message", "hint"].contains(&k.as_str()))
        .collect();
    assert!(
        extra.is_empty(),
        "`{command}`: unexpected error fields {extra:?}"
    );
}

/// The fields the command's spec promises are present with that type.
fn check_against_help(help: &Value, command: &str, value: &Value) {
    let spec = help["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == command)
        .unwrap_or_else(|| panic!("`{command}` is not in `help --json`"));
    let props = spec["output"]["properties"].as_object().unwrap();
    for (name, schema) in props {
        if name == "ok" {
            continue;
        }
        // Optional fields (doctor's `config`, say) may be absent.
        let Some(field) = value.get(name) else {
            continue;
        };
        let want = schema["type"].as_str().unwrap();
        let got = match field {
            Value::String(_) => "string",
            Value::Bool(_) => "boolean",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
            Value::Number(_) => "number",
            Value::Null => "null",
        };
        assert!(
            got == want || got == "null",
            "`{command}`.{name}: {got}, want {want}"
        );
    }
}

#[test]
fn commands_follow_the_output_contract() {
    let (help, code) = json_run(&["help"]);
    assert_eq!(code, 0);
    assert_eq!(help["exit_codes"].as_object().unwrap().len(), 5);
    assert!(help["commands"].as_array().unwrap().len() > 20);
    assert!(help["error"]["properties"]["error"].is_object());

    // Commands that read state and change nothing: run for real.
    for command in [
        vec!["version"],
        vec!["routes"],
        vec!["middleware"],
        vec!["middleware", "--config"],
        vec!["config", "show"],
        vec!["doctor", "--config"],
        vec!["db", "status"],
        vec!["task"],
    ] {
        let (value, code) = json_run(&command);
        assert_eq!(code, 0, "{command:?}: {value}");
        check_against_help(
            &help,
            command[0..command.len().min(2)]
                .join(" ")
                .as_str()
                .trim_end_matches(" --config"),
            &value,
        );
    }
    let (version, _) = json_run(&["version"]);
    assert!(version["version"].is_string());
    let (stack, _) = json_run(&["middleware"]);
    let layers = stack["middleware"].as_array().unwrap();
    assert_eq!(layers[0]["position"], 1);
    assert_eq!(layers[0]["name"], "powered_by", "outermost first");
    let (routes, _) = json_run(&["routes"]);
    assert!(routes["routes"].is_array());
}

#[test]
fn failures_have_one_shape_and_documented_exit_codes() {
    // 4: not found.
    let (value, code) = json_run(&["credentials", "show"]);
    assert_eq!(
        (code, value["error"]["code"].as_str()),
        (4, Some("credentials_not_found"))
    );
    assert!(value["error"]["hint"].is_string());

    // 3: would open an editor, and stdout is not a terminal.
    let (value, code) = json_run(&["credentials", "edit"]);
    assert_eq!(
        (code, value["error"]["code"].as_str()),
        (3, Some("needs_confirmation"))
    );
    assert!(value["error"]["hint"]
        .as_str()
        .unwrap()
        .contains("--from-file"));
    // ... and it did so without side effects.
    assert!(!example().join("config/credentials").exists());
    assert!(!scratch().join("config/credentials").exists());

    // 3 also under --yes: --yes never opens an editor.
    let (_, code) = json_run(&["credentials", "edit", "--yes"]);
    assert_eq!(code, 3);

    // 2: usage, still JSON.
    let (value, code) = json_run(&["no-such-command"]);
    assert_eq!((code, value["error"]["code"].as_str()), (2, Some("usage")));
    let (_, code) = json_run(&["routes", "--no-such-flag"]);
    assert_eq!(code, 2);

    // 1: ran and failed.
    let (value, code) = json_run(&["jobs", "tidy"]);
    assert_eq!(
        (code, value["error"]["code"].as_str()),
        (1, Some("not_configured")),
        "{value}"
    );

    // 4: an unknown command name for help, and an unknown task.
    let (_, code) = json_run(&["help", "no-such-command"]);
    assert_eq!(code, 4);
    let (value, code) = json_run(&["task", "no_such_task"]);
    assert_eq!(
        (code, value["error"]["code"].as_str()),
        (4, Some("task_not_found"))
    );
    // --json after a task's own arguments still counts.
    let out = run(&["task", "no_such_task", "a:b", "--json"]);
    assert_eq!(out.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&out.stdout).contains("task_not_found"));

    // Text mode: the same failure on stderr, nothing on stdout.
    let out = run(&["credentials", "edit"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(
        out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("error:"));
}

#[test]
fn credentials_round_trip_and_config_masks_them() {
    let dir = scratch().join("creds");
    std::fs::create_dir_all(&dir).unwrap();
    let yaml = dir.join("in.yml");
    std::fs::write(&yaml, "smtp:\n  password: hunter2-hunter2\n").unwrap();
    let run_in_copy = |args: &[&str]| {
        // A config folder of its own, so the example's stays untouched.
        let config = dir.join("config");
        if !config.exists() {
            std::fs::create_dir_all(&config).unwrap();
            for f in std::fs::read_dir(example().join("config")).unwrap() {
                let f = f.unwrap();
                std::fs::copy(f.path(), config.join(f.file_name())).unwrap();
            }
        }
        let out = Command::new(binary())
            .args(args)
            .arg("--json")
            .current_dir(&dir)
            .env("LOCO_ENV", "test")
            .env("LOCO_CONFIG_FOLDER", &config)
            .env_remove("LOCO_MASTER_KEY")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        check_shape(&args.join(" "), &value, out.status.code().unwrap());
        (value, out.stdout)
    };
    let (value, _) = run_in_copy(&["credentials", "edit", "--from-file", yaml.to_str().unwrap()]);
    assert_eq!(value["key_created"], true);
    assert_eq!(value["changed"], true);
    let (value, _) = run_in_copy(&["credentials", "show"]);
    assert_eq!(value["credentials"]["smtp"]["password"], "hunter2-hunter2");
    // The encrypted file does not hold the secret.
    let enc = std::fs::read_to_string(dir.join("config/credentials/test.yml.enc")).unwrap();
    assert!(!enc.contains("hunter2"));
    // Unchanged contents are not rewritten.
    let (value, _) = run_in_copy(&["credentials", "edit", "--from-file", yaml.to_str().unwrap()]);
    assert_eq!(value["changed"], false);
    // A config that does not use credentials prints without any secret.
    let (_, raw) = run_in_copy(&["config", "show"]);
    assert!(!String::from_utf8_lossy(&raw).contains("hunter2"));
}

/// A `credentials edit` whose editor saves nothing and waits to be stopped.
/// It needs a terminal, which `script` gives it (Linux has it everywhere, and
/// other systems take other arguments).
#[cfg(target_os = "linux")]
struct Editing {
    script: std::process::Child,
    dir: PathBuf,
    tmp: PathBuf,
    pid: String,
}

#[cfg(target_os = "linux")]
impl Editing {
    /// Starts one that keeps its temporary files in `name`, and returns once
    /// the editor has the decrypted file open.
    fn start(name: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch().join(name);
        let tmp = dir.join("tmp");
        let config = dir.join("config");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::create_dir_all(&config).unwrap();
        let editor = dir.join("editor.sh");
        let ready = dir.join("ready");
        let _ = std::fs::remove_file(&ready);
        std::fs::write(&editor, "#!/bin/sh\n: > \"$READY\"\nexec sleep 60\n").unwrap();
        std::fs::set_permissions(&editor, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut script = Command::new("script")
            .args(["--quiet", "--return", "--command"])
            .arg("echo $$ > pid; exec \"$CLI\" credentials edit 2> stderr")
            .arg("/dev/null")
            .current_dir(&dir)
            .env("SHELL", "/bin/sh")
            .env("CLI", binary())
            .env("READY", &ready)
            .env("LOCO_ENV", "test")
            .env("LOCO_CONFIG_FOLDER", &config)
            .env("EDITOR", &editor)
            .env("TMPDIR", &tmp)
            .env_remove("VISUAL")
            .env_remove("LOCO_MASTER_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        for _ in 0..600 {
            if ready.exists() {
                let pid = std::fs::read_to_string(dir.join("pid")).unwrap();
                return Self {
                    script,
                    tmp,
                    pid: pid.trim().to_string(),
                    dir,
                };
            }
            if let Some(status) = script.try_wait().unwrap() {
                let text = std::fs::read_to_string(dir.join("stderr")).unwrap_or_default();
                panic!("the command ended before its editor started: {status}: {text}");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = script.kill();
        panic!("the editor did not start");
    }

    fn folders(&self) -> Vec<PathBuf> {
        let mut found: Vec<_> = std::fs::read_dir(&self.tmp)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        found.sort();
        found
    }

    /// Sends the command (not its editor) a signal, and gives its exit code.
    fn stop(&mut self, signal: &str) -> Option<i32> {
        let sent = Command::new("kill")
            .args([format!("-{signal}"), self.pid.clone()])
            .status()
            .unwrap();
        assert!(sent.success());
        self.script.wait().unwrap().code()
    }
}

#[cfg(target_os = "linux")]
#[test]
fn credentials_edit_removes_the_decrypted_file_on_a_signal() {
    for (signal, code) in [
        ("HUP", 129),
        ("INT", 130),
        ("QUIT", 131),
        ("TERM", 143),
        ("ALRM", 142),
    ] {
        let mut editing = Editing::start(&format!("signal-{signal}"));
        let folders = editing.folders();
        assert_eq!(folders.len(), 1, "{signal}");
        assert!(folders[0].join("credentials.yml").exists(), "{signal}");
        assert_eq!(editing.stop(signal), Some(code), "{signal}");
        assert!(editing.folders().is_empty(), "{signal}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn credentials_edit_removes_what_a_killed_run_left_and_nothing_else() {
    use std::os::unix::fs::PermissionsExt;
    let mut killed = Editing::start("leftovers");
    killed.stop("KILL");
    let left = killed.folders();
    assert_eq!(left.len(), 1, "nothing can clean up after SIGKILL");
    // An editor's own copy of the file does not keep the folder.
    std::fs::write(left[0].join(".credentials.yml.swp"), "x").unwrap();

    let folder = |name: &str, mode: u32, file: &str| {
        let path = killed.tmp.join(name);
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join(file), "x").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    };
    let outside = killed.tmp.with_file_name("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("credentials.yml"), "x").unwrap();
    let link = killed.tmp.join("loco-credentials-00000000000000aa");
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    let kept = [
        folder("loco-credentials-notes", 0o700, "credentials.yml"),
        folder(
            "loco-credentials-00000000000000AB",
            0o700,
            "credentials.yml",
        ),
        folder(
            "loco-credentials-00000000000000ac",
            0o755,
            "credentials.yml",
        ),
        folder("loco-credentials-00000000000000ad", 0o700, "thesis.txt"),
        outside.join("credentials.yml"),
        link,
    ];

    let mut first = Editing::start("leftovers");
    assert!(!left[0].exists(), "the leftover is removed");
    let text = std::fs::read_to_string(first.dir.join("stderr")).unwrap();
    assert!(text.contains(left[0].to_str().unwrap()), "{text}");
    let live: Vec<_> = first
        .folders()
        .into_iter()
        .filter(|path| !kept.contains(path))
        .collect();
    assert_eq!(live.len(), 1);
    // A run beside it leaves the folder that is in use alone.
    let mut second = Editing::start("leftovers");
    assert!(live[0].join("credentials.yml").exists());
    second.stop("TERM");
    first.stop("TERM");
    for path in &kept {
        assert!(path.exists(), "{}", path.display());
    }
    assert!(!live[0].exists());
}
