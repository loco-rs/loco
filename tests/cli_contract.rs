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

const SESSION_SECRET: &str = "kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aPuEiO";

/// The production config the cases below break, one setting at a time.
const PRODUCTION: &str = r#"
logger: { enable: false, level: error, format: json }
server:
  port: 0
  binding: 0.0.0.0
  host: https://example.com
  middlewares: {}
database:
  uri: "sqlite://production.sqlite?mode=rwc"
  enable_logging: false
  connect_timeout: 500
  idle_timeout: 500
  min_connections: 1
  max_connections: 1
auth:
  session:
    secret: <%= get_env(name="SESSION_SECRET") %>
workers: { mode: ForegroundBlocking }
settings:
  stripe_key: <%= get_env(name="STRIPE") %>
"#;

/// Runs a command in production with `yaml` as its config.
fn production(name: &str, yaml: &str, secret: &str, args: &[&str]) -> (Option<i32>, String) {
    let dir = scratch().join(format!("production-{name}"));
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(dir.join("config/production.yaml"), yaml).unwrap();
    let output = dir.join("output");
    let file = std::fs::File::create(&output).unwrap();
    let mut child = Command::new(binary())
        .args(args)
        .current_dir(&dir)
        .env("LOCO_CONFIG_FOLDER", dir.join("config"))
        .env("SESSION_SECRET", secret)
        .env("STRIPE", "plain-looking-value")
        .env("MAILER_PASSWORD", "8811223344")
        .env_remove("LOCO_ENV")
        .env_remove("LOCO_MASTER_KEY")
        .stdin(Stdio::null())
        .stdout(file.try_clone().unwrap())
        .stderr(file)
        .spawn()
        .unwrap();
    // An app that starts serves until it is stopped.
    let started = std::time::Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.code();
        }
        if started.elapsed() > std::time::Duration::from_secs(20) {
            child.kill().unwrap();
            child.wait().unwrap();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    (code, std::fs::read_to_string(output).unwrap())
}

#[test]
fn an_unsafe_production_config_stops_start_and_doctor() {
    let hosts = |list: &str| {
        PRODUCTION.replace(
            "  middlewares: {}",
            &format!("  hosts: {list}\n  middlewares: {{}}"),
        )
    };
    let middleware =
        |yaml: &str| PRODUCTION.replace("middlewares: {}", &format!("middlewares: {yaml}"));
    let mailer = "mailer: { smtp: { enable: true, host: localhost, secure: true, port: <%= \
                  get_env(name=\"MAILER_PASSWORD\") %>  } }\n";

    // Good session secrets that are not base64, so they sign no token.
    const URL_SAFE: &str = "kX3vQ9zR7mB2nL8w-T5cY1hJ6gF4dS0a_PuE";
    const TWO_LINES: &str = "kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aP\ncY1hJ6gF";
    let jwt = PRODUCTION.replace(
        "auth:\n",
        "auth:\n  jwt: { secret: <%= get_env(name=\"SESSION_SECRET\") %>, expiration: 60 }\n",
    );

    // name, config, session secret, what the error names
    let cases = [
        (
            "short",
            PRODUCTION.to_string(),
            "Zq81",
            "auth.session.secret",
        ),
        ("empty", PRODUCTION.to_string(), "", "auth.session.secret"),
        (
            "public",
            PRODUCTION.to_string(),
            loco_rs::config::DEV_SESSION_SECRET,
            "auth.session.secret",
        ),
        ("hosts", hosts("[]"), SESSION_SECRET, "server.hosts"),
        (
            "blank-hosts",
            hosts("").replace("https://example.com", "http://localhost"),
            SESSION_SECRET,
            "server.hosts",
        ),
        (
            "no-host-in-list",
            hosts("[\"\"]"),
            SESSION_SECRET,
            "server.hosts",
        ),
        (
            "typo",
            middleware("{ forgery_protecton: { enable: true } }"),
            SESSION_SECRET,
            "server.middlewares.forgery_protecton",
        ),
        (
            "cors",
            middleware("{ cors: { enable: true } }"),
            SESSION_SECRET,
            "allow_origins",
        ),
        ("jwt", jwt.clone(), URL_SAFE, "auth.jwt.secret"),
        (
            "jwt-lines",
            // Unquoted, two lines are not valid YAML either.
            jwt.replace(
                "<%= get_env(name=\"SESSION_SECRET\") %>",
                "\"<%= get_env(name='SESSION_SECRET') %>\"",
            ),
            TWO_LINES,
            "auth.jwt.secret",
        ),
        (
            "bad-value",
            format!("{PRODUCTION}{mailer}"),
            SESSION_SECRET,
            "mailer.smtp.port",
        ),
    ];
    for (name, yaml, secret, named) in cases {
        for args in [
            &["start", "--environment", "production"][..],
            &["doctor", "--production"],
            &["doctor", "--environment", "production"],
        ] {
            let (code, output) = production(name, &yaml, secret, args);
            assert!(
                code.is_some_and(|code| code != 0),
                "{name}: {args:?} ended with {code:?}\n{output}"
            );
            assert!(output.contains(named), "{name}: {args:?}\n{output}");
            assert!(!output.contains("8811223344"), "{name}: {args:?}\n{output}");
            if !secret.is_empty() {
                assert!(!output.contains(secret), "{name}: {args:?}\n{output}");
            }
        }
    }

    // The same config is fine without the mistake.
    let (code, output) = production("fine", PRODUCTION, SESSION_SECRET, &["doctor", "-p"]);
    assert_eq!(code, Some(0), "{output}");
}

#[test]
fn config_show_hides_what_came_from_a_variable() {
    let (code, output) = production(
        "show",
        PRODUCTION,
        SESSION_SECRET,
        &["config", "show", "--environment", "production"],
    );
    assert_eq!(code, Some(0), "{output}");
    assert!(output.contains("stripe_key"), "{output}");
    assert!(!output.contains("plain-looking-value"), "{output}");
    assert!(!output.contains(SESSION_SECRET), "{output}");
}
