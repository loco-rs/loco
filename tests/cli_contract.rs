//! The CLI output contract, checked against a real app binary.
//!
//! Builds `examples/orm_blog` and runs its `cargo loco` binary with piped
//! stdio (so never a terminal), checking for every command that:
//!
//! - under `--json` stdout is exactly one JSON object, with a boolean `ok`
//!   that agrees with the exit status;
//! - a failure is `{"ok":false,"error":{"code","message","hint"}}` with a
//!   snake_case code and an exit status of 1, 2, 3 or 4 as documented;
//! - nothing prompts: a command that needs a question answered exits 3;
//! - every command of `help --json` runs for real, in a copy of the app
//!   (`every_command_prints_one_json_object`); a new command needs a row there.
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
            .args(["build", "--bin", "orm_blog-cli", "--example", "playground"])
            .args(["--features", "console"])
            .arg("--manifest-path")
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

/// The database of a command that is not about one, a file where it runs. The
/// example's own setting is the server's shared schema, which it would migrate.
const SQLITE: &str = "sqlite://contract.sqlite?mode=rwc";

fn run(args: &[&str]) -> Output {
    run_with_input(args, "")
}

/// The same with `input` on its stdin.
fn run_with_input(args: &[&str], input: &str) -> Output {
    use std::io::Write;
    let mut child = Command::new(binary())
        .args(args)
        .current_dir(scratch())
        .env("LOCO_ENV", "test")
        .env("LOCO_CONFIG_FOLDER", example().join("config"))
        .env("ORM_PG_URL", SQLITE)
        .env_remove("LOCO_MASTER_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run the app");
    let mut stdin = child.stdin.take().unwrap();
    // The command may end before it has read everything.
    let _ = stdin.write_all(input.as_bytes());
    drop(stdin);
    child.wait_with_output().unwrap()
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
        error["hint"].as_str().is_some_and(|hint| !hint.is_empty()),
        "`{command}`: no hint in {value}"
    );
    assert_ne!(code_name, "error", "`{command}`: {value}");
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
    if spec["streaming"] == true {
        return;
    }
    let props = spec["output"]["properties"].as_object().unwrap();
    for (name, schema) in props {
        if name == "ok" {
            continue;
        }
        // Optional fields (doctor's `config`, say) may be absent.
        let Some(field) = value.get(name) else {
            continue;
        };
        // The empty schema, for a field of any type.
        let Some(want) = schema["type"].as_str() else {
            continue;
        };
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
    for name in value.as_object().unwrap().keys() {
        assert!(
            props.contains_key(name),
            "`{command}` prints `{name}`, which `help --json` does not name: {value}"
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

    // No command below creates the database it reads.
    let (value, code) = json_run(&["db", "migrate"]);
    assert_eq!(code, 0, "{value}");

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

/// Looking at the migrations of a database that is not there yet says so and does not make it.
#[test]
fn db_status_does_not_create_a_sqlite_file() {
    let dir = scratch().join("status");
    let url = format!("sqlite://{}/new.sqlite?mode=rwc", dir.display());
    let out = Command::new(binary())
        .args(["db", "status", "--json"])
        .current_dir(scratch())
        .env("LOCO_ENV", "test")
        .env("LOCO_CONFIG_FOLDER", example().join("config"))
        .env("ORM_PG_URL", url)
        .stdin(Stdio::null())
        .output()
        .expect("run the app");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !out.status.success() && stdout.contains("does not exist"),
        "{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!dir.exists());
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

    // The types are the migrations', which the fields alone do not tell.
    let (value, _) = json_run(&["describe"]);
    let models = value["models"].as_array().unwrap();
    let post = models.iter().find(|m| m["name"] == "Post").unwrap();
    for (column, wanted) in [
        ("title", "varchar(200)"),
        ("body", "text"),
        ("published_at", "timestamptz"),
        ("created_at", "timestamp"),
    ] {
        let columns = post["columns"].as_array().unwrap();
        let found = columns.iter().find(|c| c["name"] == column).unwrap();
        assert_eq!(found["type"], wanted, "{column}");
    }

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

/// A free port, and on Linux the socket that keeps it for the server a test starts: it never listens, and
/// the kernel gives the port to nobody else.
fn held_port() -> (u16, Option<tokio::net::TcpSocket>) {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_reuseaddr(true).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = socket.local_addr().unwrap().port();
    // Elsewhere a second socket cannot use the port.
    (port, cfg!(target_os = "linux").then_some(socket))
}

/// A stop is a success, and a client in the middle of a request does not keep
/// the process alive.
#[cfg(unix)] // needs SIGTERM
#[test]
fn sigterm_stops_the_server_with_status_0() {
    use std::{
        io::{Read, Write},
        net::TcpStream,
        time::{Duration, Instant},
    };

    let (port, _held) = held_port();
    let dir = scratch().join("sigterm");
    std::fs::create_dir_all(&dir).unwrap();
    let mut server = Command::new(binary())
        .args(["start", "--binding", "127.0.0.1", "--port"])
        .arg(port.to_string())
        .current_dir(&dir)
        .env("LOCO_ENV", "test")
        .env("LOCO_CONFIG_FOLDER", example().join("config"))
        .env("ORM_PG_URL", SQLITE)
        .env_remove("LOCO_MASTER_KEY")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let mut half_sent = loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(client) => break client,
            Err(err) => assert!(started.elapsed() < Duration::from_secs(30), "{err}"),
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    half_sent.write_all(b"GET /_ping HTTP/1.1\r\n").unwrap();
    // The server answers a later connection, so it has accepted the first.
    let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    client
        .write_all(b"GET /_ping HTTP/1.1\r\nhost: localhost\r\n\r\n")
        .unwrap();
    assert!(client.read(&mut [0; 1024]).unwrap() > 0);

    let status = Command::new("kill")
        .args(["-TERM", &server.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let stopping = Instant::now();
    let status = loop {
        if let Some(status) = server.try_wait().unwrap() {
            break status;
        }
        if stopping.elapsed() > Duration::from_secs(15) {
            server.kill().unwrap();
            panic!("the server is still running");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(status.code(), Some(0));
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
            .env("ORM_PG_URL", SQLITE)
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
    let (value, _) = run_in_copy(&["credentials:fetch", "smtp.password"]);
    assert_eq!(value["value"], "hunter2-hunter2");
    let (value, _) = run_in_copy(&["credentials:fetch", "smtp"]);
    assert_eq!(value["value"]["password"], "hunter2-hunter2");
    let (value, _) = run_in_copy(&["credentials:fetch", "smtp.user"]);
    let message = value["error"]["message"].as_str().unwrap();
    assert!(message.contains("smtp.user"), "{message}");
    // It is made to be committed and read by the server's user; the key is not.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |file: &str| {
            let path = dir.join("config").join(file);
            std::fs::metadata(path).unwrap().permissions().mode() & 0o777
        };
        assert_eq!(
            mode("credentials/test.yml.enc"),
            mode("test.yaml") | 0o200,
            "as any new file"
        );
        assert_eq!(mode("credentials/test.key"), 0o600);
    }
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
        .env("LOCO_ACTOR", "cli contract")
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
    let migrate = ["db", "migrate", "--write", "--environment", "production"];
    let (code, output) = production("fine", PRODUCTION, SESSION_SECRET, &migrate);
    assert_eq!(code, Some(0), "{output}");
    let (code, output) = production(
        "fine",
        PRODUCTION,
        SESSION_SECRET,
        &["doctor", "--environment", "production"],
    );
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

/// The example app run as in production, in a folder of its own.
struct Production {
    dir: PathBuf,
    uri: String,
}

struct Ran {
    code: i32,
    error: String,
    stderr: String,
}

impl Production {
    /// On SQLite and, with `ORM_PG_URL` set, on PostgreSQL in a schema per
    /// test. Its database is migrated.
    fn each(test: &str) -> Vec<Self> {
        let sqlite = scratch().join(format!("{test}_sqlite"));
        let mut all = vec![Self {
            uri: format!("sqlite://{}?mode=rwc", sqlite.join("app.sqlite").display()),
            dir: sqlite,
        }];
        if let Ok(url) = std::env::var("ORM_PG_URL") {
            let schema = format!("cli_{test}");
            all.push(Self {
                uri: format!("{url}?options=-csearch_path%3D{schema}"),
                dir: scratch().join(format!("{test}_postgres")),
            });
            let app = Self {
                uri: url,
                dir: scratch().join(format!("{test}_setup")),
            };
            app.prepare();
            // It only makes the schema: its own is the one other tests share.
            let config = app.dir.join("config/production.yaml");
            let yaml = std::fs::read_to_string(&config).unwrap();
            let left = yaml.replace("auto_migrate: true", "auto_migrate: false");
            assert_ne!(yaml, left);
            std::fs::write(&config, left).unwrap();
            let sql = format!("DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}");
            for sql in sql.split(';') {
                let ran = app.run(&["eval", &format!("sql(\"{sql}\")"), "--write"]);
                assert_eq!(ran.code, 0, "{}", ran.stderr);
            }
        }
        for app in &all {
            app.prepare();
            let ran = app.run(&["db", "migrate", "--write"]);
            assert_eq!(ran.code, 0, "{}", ran.stderr);
        }
        all
    }

    fn prepare(&self) {
        let config = self.dir.join("config");
        std::fs::create_dir_all(&config).unwrap();
        let test = std::fs::read_to_string(example().join("config/test.yaml")).unwrap();
        let yaml: String = test
            .lines()
            .map(|line| {
                if line.trim_start().starts_with("uri:") {
                    format!("  uri: \"{}\"\n", self.uri)
                } else {
                    format!("{line}\n")
                }
            })
            .collect();
        std::fs::write(config.join("production.yaml"), yaml).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(binary());
        command
            .args(args)
            .current_dir(&self.dir)
            .env("LOCO_ENV", "production")
            .env("LOCO_CONFIG_FOLDER", self.dir.join("config"))
            .env("LOCO_ACTOR", "ada")
            .env_remove("LOCO_AUDIT_LOG")
            .env_remove("LOCO_MASTER_KEY")
            .stdin(Stdio::null());
        command
    }

    fn run(&self, args: &[&str]) -> Ran {
        Self::ran(self.command(args).arg("--json").output().unwrap())
    }

    fn ran(out: Output) -> Ran {
        let value: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        Ran {
            code: out.status.code().expect("exited by signal"),
            error: value["error"]["code"].as_str().unwrap_or("").to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// Runs `console` with `input` typed into a pipe.
    fn console(&self, args: &[&str], input: &str) -> Ran {
        use std::io::Write;
        let mut child = self
            .command(&[&["console"], args].concat())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        // The console may stop before it has read everything.
        let _ = stdin.write_all(input.as_bytes());
        drop(stdin);
        Self::ran(child.wait_with_output().unwrap())
    }

    fn records(&self) -> Vec<Value> {
        std::fs::read_to_string(self.dir.join("log/audit.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).expect("a line of JSON"))
            .collect()
    }

    fn users(&self) -> String {
        let out = self
            .command(&["eval", "User::count()", "--json"])
            .output()
            .unwrap();
        let value: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        assert_eq!(
            value["ok"],
            true,
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        value["value"].to_string()
    }
}

/// Every command that changes something, as typed.
const PRODUCTION_WRITES: &[&[&str]] = &[
    &["credentials", "edit", "--from-file", "in.yml"],
    &["task", "prune_drafts"],
    &["runner", "1"],
    &["scheduler", "--config", "in.yml"],
    &["db", "create"],
    &["db", "prepare"],
    &["db", "drop"],
    &["db", "migrate"],
    &["db", "migrate", "--to", "0"],
    &["db", "forward"],
    &["db", "rollback"],
    &["db", "redo"],
    &["db", "reset"],
    &["db", "truncate"],
    &["db", "seed"],
    &["db", "schema", "load"],
    &["db", "fixtures", "load"],
    &["db", "migrations", "import"],
    &["db", "migrations", "repair"],
    &["jobs", "cancel", "--name", "a"],
    &["jobs", "tidy"],
    &["jobs", "purge"],
    &["jobs", "import", "--file", "a.yaml"],
    &["jobs", "retry", "--id", "1"],
    &["jobs", "requeue"],
];

#[test]
fn a_production_write_needs_the_flag_an_actor_and_a_record() {
    let app = Production::each("gate").remove(0);
    std::fs::write(app.dir.join("in.yml"), "a: 1\n").unwrap();
    let before = app.records().len();
    for args in PRODUCTION_WRITES {
        let ran = app.run(&[*args, &["--yes"]].concat());
        assert_eq!((ran.code, &*ran.error), (3, "write_required"), "{args:?}");
    }
    let with_flag = PRODUCTION_WRITES
        .iter()
        .copied()
        .chain([&["console"][..], &["eval", "1"]]);
    for args in with_flag {
        let args = [args, &["--yes", "--write", "--json"]].concat();
        for actor in [None, Some(""), Some(" ")] {
            let mut command = app.command(&args);
            command.env_remove("LOCO_ACTOR");
            if let Some(actor) = actor {
                command.env("LOCO_ACTOR", actor);
            }
            let ran = Production::ran(command.output().unwrap());
            assert_eq!((ran.code, &*ran.error), (3, "actor_required"), "{args:?}");
        }
        // A folder is no file to write to.
        let mut command = app.command(&args);
        command.env("LOCO_AUDIT_LOG", &app.dir);
        let ran = Production::ran(command.output().unwrap());
        assert_eq!((ran.code, &*ran.error), (3, "audit_failed"), "{args:?}");
    }
    assert_eq!(app.records().len(), before, "nothing ran");
    assert!(!app.dir.join("config/credentials").exists());
    assert!(app.dir.join("app.sqlite").exists());
    assert_eq!(app.users(), "0");
}

#[test]
fn a_production_write_is_recorded_even_when_it_removes_the_data() {
    for app in Production::each("audit") {
        std::fs::write(app.dir.join("in.yml"), "a: 1\n").unwrap();
        let start = app.records().len();
        let mut commands = vec![
            "credentials edit --from-file in.yml --write",
            "task prune_drafts password:hunter2 --write",
            "db truncate --yes --write",
            "db reset --yes --write",
        ];
        // Dropping the test server's database would end the other tests.
        if app.uri.starts_with("sqlite") {
            commands.push("db drop --yes --write");
        }
        for command in &commands {
            let args: Vec<&str> = command.split(' ').collect();
            // Its output is thrown away.
            let status = app
                .command(&args)
                .env("LOCO_ACTOR", "ada\naudit: actor=eve")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .unwrap();
            // What destroys the data of production is refused, `--write` or not.
            if command.starts_with("db ") {
                assert_eq!(status.code(), Some(3), "{command}");
            }
        }
        let records = app.records();
        assert_eq!(records.len() - start, commands.len(), "{records:?}");
        for (record, command) in records[start..].iter().zip(&commands) {
            assert_eq!(record["actor"], "ada\naudit: actor=eve");
            assert_eq!(record["environment"], "production");
            assert!(record["time"].as_str().unwrap().ends_with('Z'));
            let recorded = record["command"].as_str().unwrap();
            if command.contains("password") {
                assert!(!recorded.contains("hunter2"), "{recorded}");
                assert!(recorded.starts_with("task prune_drafts"), "{recorded}");
            } else {
                assert_eq!(recorded, *command);
            }
        }
    }
}

/// A schedule given on the command line needs the permission of a write, the
/// deployed one does not. Either way every job is recorded before it runs.
#[cfg(unix)] // stops the program with SIGTERM
#[test]
fn a_production_schedule_is_allowed_and_recorded() {
    use std::time::{Duration, Instant};

    let jobs = "
jobs:
  prune:
    run: prune_drafts
    schedule: 0 0 0 1 1 *
    run_on_start: true
  mark:
    run: \"echo password=hunter2 >> shell-ran\"
    shell: true
    schedule: 0 0 0 1 1 *
    run_on_start: true
";
    for app in Production::each("schedule") {
        std::fs::write(app.dir.join("jobs.yaml"), jobs).unwrap();
        let shell_ran = app.dir.join("shell-ran");
        // Starts the scheduler, and stops it after `wait` says so.
        let schedule = |command: &mut Command, wait: &dyn Fn() -> bool| {
            let mut scheduler = command
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let started = Instant::now();
            while !wait() {
                assert!(started.elapsed() < Duration::from_secs(30), "no job ran");
                assert_eq!(scheduler.try_wait().unwrap(), None, "it ended");
                std::thread::sleep(Duration::from_millis(50));
            }
            let stopped = Command::new("kill")
                .args(["-TERM", &scheduler.id().to_string()])
                .status()
                .unwrap();
            assert!(stopped.success());
            assert_eq!(scheduler.wait().unwrap().code(), Some(0));
        };
        let commands_since = |start: usize| {
            let mut commands: Vec<String> = app.records()[start..]
                .iter()
                .map(|record| format!("{}: {}", record["actor"], record["command"]))
                .collect();
            commands.sort();
            commands
        };

        // The caller's own file, with the permission.
        let start = app.records().len();
        let args = ["scheduler", "--config", "jobs.yaml", "--write"];
        schedule(&mut app.command(&args), &|| {
            shell_ran.exists() && app.records().len() >= start + 3
        });
        assert_eq!(
            commands_since(start),
            [
                r#""ada": "--write task prune_drafts""#,
                r#""ada": "scheduler --config jobs.yaml --write""#,
                r#""ada": "scheduler --name mark""#,
            ]
        );
        let records = app.records();
        let shell = records[start..]
            .iter()
            .find(|record| record["command"] == "scheduler --name mark")
            .unwrap();
        let code = shell["code"].as_str().unwrap();
        assert!(code.starts_with("echo password="), "{code}");
        assert!(!code.contains("hunter2"), "{code}");

        // The deployed schedule runs as it is.
        std::fs::remove_file(&shell_ran).unwrap();
        let start = app.records().len();
        let mut command = app.command(&["scheduler"]);
        command
            .env("SCHEDULER_CONFIG", "jobs.yaml")
            .env_remove("LOCO_ACTOR");
        schedule(&mut command, &|| {
            shell_ran.exists() && app.records().len() >= start + 2
        });
        assert_eq!(
            commands_since(start),
            [
                r#""scheduler": "--write task prune_drafts""#,
                r#""scheduler": "scheduler --name mark""#,
            ]
        );

        // A shell job that cannot be recorded does not run.
        std::fs::remove_file(&shell_ran).unwrap();
        let mut command = app.command(&["scheduler"]);
        command
            .env("SCHEDULER_CONFIG", "jobs.yaml")
            .env("LOCO_AUDIT_LOG", &app.dir);
        let started = Instant::now();
        schedule(&mut command, &|| started.elapsed() > Duration::from_secs(3));
        assert!(!shell_ran.exists(), "it ran without a record");
    }
}

#[test]
fn production_eval_and_console_change_nothing_without_the_flag() {
    let insert = r#"User::create(#{name: "ada", email: "a@example.com", password: "12341234"})"#;
    let hidden = "sql(\"/* a /* b */ */ COMMIT\")";
    let marked = "sql(\"\u{feff}COMMIT\")";
    for app in Production::each("readonly") {
        let start = app.records().len();
        for source in [
            insert,
            hidden,
            marked,
            r#"sql("DELETE FROM users")"#,
            r#"app.post("/api/users", #{}).status"#,
        ] {
            for flags in [&[][..], &["--read-only"], &["--sandbox"]] {
                let input = format!("{source}\n{insert}\n1\n");
                let ran = app.console(flags, &input);
                // A sandbox takes writes to the database, and undoes them.
                let allowed =
                    flags == ["--sandbox"] && (source == insert || source.contains("DELETE"));
                let expected = if allowed { 0 } else { 3 };
                assert_eq!(ran.code, expected, "{source} {flags:?}: {}", ran.stderr);
            }
            let ran = app.run(&["eval", source]);
            assert_eq!((ran.code, &*ran.error), (3, "read_only"), "{source}");
        }
        // SQLite's own guard refuses these where Loco's does not know them for a write.
        let ran = app.run(&["eval", r#"sql("WITH x AS (SELECT 1) DELETE FROM users")"#]);
        assert_eq!((ran.code, &*ran.error), (3, "read_only"), "{}", ran.stderr);
        assert_eq!(app.records().len(), start, "reads are not recorded");
        // Whoever is at the prompt of `psql` can turn a read-only setting off, and `sqlite3`
        // empties a file for `.trace FILE` whatever its flags.
        let ran = app.run(&["dbconsole"]);
        assert_eq!((ran.code, &*ran.error), (3, "read_only"), "{}", ran.stderr);
        if app.uri.starts_with("postgres") {
            // `psql` prints, and stdout still has the one object.
            for (flags, input, code) in [
                (&["--write", "-p"][..], "SELECT 'psql ' || 'ran'", 0),
                (&["--write"], "", 1),
            ] {
                use std::io::Write;
                let mut child = app
                    .command(&[&["dbconsole", "--json"], flags].concat())
                    .env_remove("PGPASSWORD")
                    .env("PGPASSFILE", app.dir.join("none"))
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap();
                let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
                let out = child.wait_with_output().unwrap();
                let value: Value = serde_json::from_slice(&out.stdout).expect("one object");
                let stderr = String::from_utf8_lossy(&out.stderr);
                assert_eq!(value["ok"], code == 0, "{value} {stderr}");
                assert_eq!(out.status.code(), Some(code), "{value} {stderr}");
                assert_eq!(stderr.contains("psql ran"), code == 0, "{stderr}");
            }
        }
        assert_eq!(app.console(&[], "User::count()\n").code, 0);
        assert_eq!(app.users(), "0");
        // The two prompts opened with `--write` are.
        let opened = if app.uri.starts_with("postgres") {
            2
        } else {
            0
        };
        assert_eq!(app.records().len(), start + opened);
    }
}

/// The commands that start the app and only read.
const PRODUCTION_READS: &[&[&str]] = &[
    &["doctor"],
    &["middleware"],
    &["task"],
    &["db", "status"],
    &["db", "version"],
    &["db", "abort-if-pending-migrations"],
    &["db", "migrations", "import", "--dry-run"],
    &["jobs", "list"],
    &["jobs", "dump"],
    &["db", "schema", "dump"],
    &["db", "seed", "--dump"],
];

/// What an app writes as it starts, in `Hooks::after_context`, is a write too.
#[test]
fn a_reading_command_in_production_starts_an_app_that_cannot_write() {
    for app in Production::each("start") {
        let path = app.dir.join("config/production.yaml");
        let (queue, table) = if app.uri.starts_with("postgres") {
            ("Postgres", "pg_loco_queue")
        } else {
            ("Sqlite", "sqlt_loco_queue")
        };
        let counts = format!("[Tag::count(), sql(\"SELECT count(*) AS n FROM {table}\")[0].n]");
        let plain = std::fs::read_to_string(&path)
            .unwrap()
            .replace("ForegroundBlocking", "BackgroundQueue")
            + &format!(
                "\nqueue: {{ kind: {queue}, uri: \"{}\" }}\nstorage: {{ kind: Local, path: \"{}\" }}\n",
                app.uri,
                app.dir.join("files").display()
            );
        std::fs::write(&path, &plain).unwrap();
        // The job the app queues as it starts is for each post.
        let post = r#"let u = User::create(#{name: "ada", email: "ada@start.example", password: "12341234"});
            Post::create(#{title: "a", slug: "a", body: "a", author_id: u.id}); 1"#;
        for args in [
            &["db", "migrate", "--write"][..],
            &["eval", post, "--write"],
        ] {
            let ran = app.run(args);
            assert_eq!(ran.code, 0, "{args:?}: {}", ran.stderr);
        }
        let written = || {
            let out = app.command(&["eval", &counts, "--json"]).output().unwrap();
            let said: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert!(said["value"].is_array(), "{said}");
            (
                said["value"].clone(),
                app.dir.join("files/started").exists(),
            )
        };
        let (before, recorded) = (written(), app.records().len());
        for args in PRODUCTION_READS {
            let ran = app.run(args);
            // The config of this app is not one for production, and it has no `Hooks::dump`.
            let expected = match *args {
                ["doctor"] => (1, "doctor_failed"),
                ["db", "seed", "--dump"] => (1, "no_dump"),
                _ => (0, ""),
            };
            assert_eq!(
                (ran.code, &*ran.error),
                expected,
                "{args:?}: {}",
                ran.stderr
            );
        }
        for (write, handled) in [
            ("row", false),
            ("row", true),
            ("job", true),
            ("file", false),
            ("file", true),
        ] {
            let start = format!("settings: {{ on_start: [{write}], handled: {handled} }}\n");
            std::fs::write(&path, format!("{plain}{start}")).unwrap();
            for args in PRODUCTION_READS.iter().copied().chain([&["eval", "1"][..]]) {
                let ran = app.run(args);
                let got = (ran.code, &*ran.error);
                assert_eq!(got, (3, "read_only"), "{start}{args:?}: {}", ran.stderr);
            }
            let console = app.console(&[], "1\n");
            assert_eq!(console.code, 3, "{start}{}", console.stderr);
            // These do not start the app.
            for args in [&["routes"], &["describe"]] {
                let ran = app.run(args);
                assert_eq!(ran.code, 0, "{start}{args:?}: {}", ran.stderr);
            }
        }
        std::fs::write(&path, &plain).unwrap();
        assert_eq!(written(), before);
        assert_eq!(app.records().len(), recorded, "nothing was written");

        // With the flag the app may, and whoever asked for it is on record.
        std::fs::write(&path, format!("{plain}settings: {{ on_start: [row] }}\n")).unwrap();
        let mut command = app.command(&["db", "status", "--write", "--json"]);
        command.env_remove("LOCO_ACTOR");
        let ran = Production::ran(command.output().unwrap());
        assert_eq!((ran.code, &*ran.error), (3, "actor_required"));
        let ran = app.run(&["db", "status", "--write"]);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        let records = app.records();
        assert_eq!(records.len(), recorded + 1, "{records:?}");
        std::fs::write(&path, &plain).unwrap();
        assert_ne!(written().0, before.0);
    }
}

/// A database nothing was done to yet is read too.
#[test]
fn a_reading_command_in_production_reads_an_empty_database() {
    for app in Production::each("empty") {
        let drop = if app.uri.starts_with("postgres") {
            let drop = r#"sql("DROP SCHEMA cli_empty CASCADE")"#;
            let create = r#"sql("CREATE SCHEMA cli_empty")"#;
            vec![drop, create]
        } else {
            std::fs::remove_file(app.dir.join("app.sqlite")).unwrap();
            Vec::new()
        };
        for sql in drop {
            let ran = app.run(&["eval", sql, "--write"]);
            assert_eq!(ran.code, 0, "{}", ran.stderr);
        }
        for args in PRODUCTION_READS {
            let ran = app.run(args);
            assert_ne!(ran.error, "read_only", "{args:?}: {}", ran.stderr);
        }
    }
}

/// `cargo playground` runs whatever code the file has.
#[test]
fn the_playground_runs_in_production_with_the_flag_an_actor_and_a_record() {
    let program = binary().parent().unwrap().join("examples/playground");
    for app in Production::each("playground") {
        let start = app.records().len();
        let config = app.dir.join("config");
        std::fs::copy(
            config.join("production.yaml"),
            config.join("development.yaml"),
        )
        .unwrap();
        let tags = || {
            let out = app.command(&["eval", "Tag::count()", "--json"]).output();
            let value: Value = serde_json::from_slice(&out.unwrap().stdout).unwrap();
            value["value"].clone()
        };
        let none = tags();
        let run = |env: &str, actor: &str, args: &[&str]| {
            // The environment of the other commands.
            let mut command = Command::new(&program);
            command
                .args(args)
                .current_dir(&app.dir)
                .env("LOCO_ENV", env)
                .env("LOCO_CONFIG_FOLDER", &config)
                .env("LOCO_ACTOR", actor)
                .env_remove("LOCO_AUDIT_LOG")
                .env_remove("LOCO_MASTER_KEY");
            let out = command.output().unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            (out.status.code(), stderr)
        };
        // The database is one of production under any name.
        for (env, args) in [
            ("production", &[][..]),
            ("development", &[]),
            ("production", &["-e", "development"]),
        ] {
            let (code, stderr) = run(env, "ada", args);
            assert_eq!(code, Some(3), "{env} {args:?}: {stderr}");
            assert!(stderr.contains("cargo playground -- --write"), "{stderr}");
            let (code, stderr) = run(env, "", &[args, &["--write"]].concat());
            assert_eq!(code, Some(3), "{env} {args:?}: {stderr}");
            assert!(stderr.contains("LOCO_ACTOR"), "{stderr}");
        }
        assert_eq!(app.records().len(), start);
        assert_eq!(tags(), none, "nothing was written");

        let (code, stderr) = run("production", "ada", &["--write"]);
        assert_eq!(code, Some(0), "{stderr}");
        let records = app.records();
        assert_eq!(records.len(), start + 1, "{records:?}");
        assert_eq!(records[start]["command"], "playground --write");
        assert_ne!(tags(), none);
    }
}

#[test]
fn the_code_that_writes_to_production_is_recorded() {
    let code = r#"sql("UPDATE users SET name = 'b', password = 'hunter2' WHERE id = 7")"#;
    for app in Production::each("code") {
        let start = app.records().len();
        app.run(&["eval", code, "--write"]);
        app.console(&["--write"], &format!("{code}\n1 +\n1\n"));
        let records = app.records();
        let codes: Vec<&str> = records[start..]
            .iter()
            .filter_map(|record| record["code"].as_str())
            .collect();
        assert_eq!(codes.len(), 3, "{records:?}");
        for code in &codes[..2] {
            assert!(code.contains("UPDATE users"), "{code}");
            assert!(!code.contains("hunter2"), "{code}");
        }
        assert_eq!(codes[2], "1 +\n1");
    }
}

#[test]
fn a_console_that_refused_a_line_says_so_after_a_reload() {
    let app = Production::each("reload").remove(0);
    let write = "sql(\"DELETE FROM users\")\n";
    let console = |input: &str| {
        use std::io::Write;
        let mut child = app
            .command(&["console"])
            // The build of `reload()`: the binary stays as it is.
            .env("CARGO", "true")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        Production::ran(child.wait_with_output().unwrap())
    };
    assert_eq!(console(&format!("{write}reload()\n")).code, 3);
    assert_eq!(console("1 + 1\nreload()\n").code, 0);
}

/// Nobody typed `--write`, so the record is how a migration at boot is noticed.
#[test]
fn a_start_that_migrates_production_is_recorded() {
    const STARTS: &str = "logger: { enable: true, level: info, format: json }";
    let config = PRODUCTION
        .replace(
            "logger: { enable: false, level: error, format: json }",
            STARTS,
        )
        .replace(
            "  connect_timeout",
            "  auto_migrate: true\n  connect_timeout",
        );
    let args = ["start", "--no-banner", "--environment", "production"];
    let start = |dir: &str| {
        let (_, said) = production(dir, &config, SESSION_SECRET, &args);
        let file = scratch().join(format!("production-{dir}/log/audit.jsonl"));
        let records: Vec<Value> = std::fs::read_to_string(file)
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        (records, said)
    };
    let (records, said) = start("start-audit");
    assert_eq!(records.len(), 1, "{said}");
    assert_eq!(records[0]["actor"], "cli contract");
    assert_eq!(
        records[0]["command"],
        "start --no-banner --environment production"
    );
    let changes = records[0]["changes"].as_array().unwrap();
    assert!(!changes.is_empty());
    for change in changes {
        assert!(
            change.as_str().unwrap().starts_with("migrate 2"),
            "{change}"
        );
    }
    assert!(said.contains("audit: actor="), "{said}");
    // Nothing is pending the second time.
    assert_eq!(start("start-audit").0.len(), 1);
}

/// What reads a log in JSON reads stdout: the banner and the progress of the
/// migrations are lines of the log too. A person's question gets its answer.
#[cfg(unix)] // stops the program with SIGTERM
#[test]
fn stdout_is_json_when_the_log_is() {
    use std::time::{Duration, Instant};

    for app in Production::each("json_log") {
        let config = app.dir.join("config/production.yaml");
        let yaml = std::fs::read_to_string(&config).unwrap();
        // The logger's block is the first one.
        let json = yaml
            .replacen("enable: false", "enable: true", 1)
            .replacen("format: compact", "format: json", 1)
            // What `start` refuses in production.
            .replace("http://localhost", "https://example.com")
            .replace("dangerously_truncate: true", "dangerously_truncate: false")
            .replace("dangerously_recreate: true", "dangerously_recreate: false")
            .replace("b2NhbGxvYmxvZy1zZWNyZXQ=", SESSION_SECRET)
            .replace(
                "strategies: [jwt]",
                &format!("session: {{ secret: {SESSION_SECRET} }}\n  strategies: [jwt]"),
            );
        assert_ne!(yaml, json);
        std::fs::write(&config, json).unwrap();

        let messages = |stdout: &str| -> Vec<String> {
            let line = |line: &str| -> Value {
                serde_json::from_str(line).unwrap_or_else(|_| panic!("not JSON: {line:?}"))
            };
            stdout
                .lines()
                .map(|text| line(text)["fields"]["message"].to_string())
                .collect()
        };
        let said = |args: &[&str]| {
            let out = app.command(args).output().unwrap();
            assert!(out.status.success(), "{args:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let reverted = messages(&said(&["db", "rollback", "1", "--write"]));
        assert!(reverted.iter().any(|m| m.contains(": reverted (")));
        let migrated = messages(&said(&["db", "migrate", "--write"]));
        assert!(migrated.iter().any(|m| m.contains(": migrated (")));
        assert!(said(&["db", "status"]).contains("Migration ID"));

        let (port, _held) = held_port();
        let log = app.dir.join("stdout.log");
        let mut server = app
            .command(&["start", "--binding", "127.0.0.1", "--port"])
            .arg(port.to_string())
            .stdout(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err()
            && started.elapsed() < Duration::from_secs(30)
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        let stop = Command::new("kill")
            .args(["-TERM", &server.id().to_string()])
            .status();
        assert!(stop.unwrap().success());
        server.wait().unwrap();
        let lines = messages(&std::fs::read_to_string(&log).unwrap());
        let listening = format!("\"listening on http://127.0.0.1:{port}\"");
        assert!(lines.contains(&listening), "{lines:?}");
    }
}

/// `watch` ends what it started, prints its object and names the environment it was given.
#[cfg(unix)] // needs SIGTERM and an executable script
#[test]
fn a_stopped_watch_ends_its_program_and_prints_one_object() {
    use std::{
        os::unix::fs::PermissionsExt,
        time::{Duration, Instant},
    };

    let dir = scratch().join("watch");
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("cargo-watch");
    let script = "#!/bin/sh\ntrap 'echo stopped >> seen; exit 1' TERM\n\
                  echo \"$@\" > started && mv started seen\nwhile :; do sleep 0.1; done\n";
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut paths = vec![dir.clone()];
    paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let seen = dir.join("seen");
    for signal in ["-INT", "-TERM"] {
        let _ = std::fs::remove_file(&seen);
        let watch = Command::new(binary())
            .args(["watch", "--server-and-worker", "-e", "test", "--json"])
            .current_dir(&dir)
            .env("PATH", std::env::join_paths(&paths).unwrap())
            .env("LOCO_ENV", "development")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while !seen.exists() && started.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let sent = Command::new("kill")
            .args([signal, &watch.id().to_string()])
            .status();
        assert!(sent.unwrap().success());
        let out = watch.wait_with_output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{signal}: {stdout}");
        let object: Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(object["ok"], true, "{signal}");
        assert_eq!(
            std::fs::read_to_string(&seen).unwrap(),
            "-s cargo loco start --environment test --server-and-worker\nstopped\n",
            "{signal}"
        );
    }
}

/// `-e development` names another environment, and the database stays the one it is.
#[test]
fn a_database_of_production_is_guarded_under_any_name() {
    for app in Production::each("marked") {
        let config = app.dir.join("config");
        std::fs::copy(
            config.join("production.yaml"),
            config.join("development.yaml"),
        )
        .unwrap();
        std::fs::write(app.dir.join("in.yml"), "a: 1\n").unwrap();
        // Told to be in production and not, and with `-e` or without.
        let named = |env: &str, args: &[&str]| {
            let mut command = app.command(args);
            command.env("LOCO_ENV", env).args(["--json", "--yes"]);
            command
        };
        let development = |args: &[&str]| named("development", args);
        let overridden =
            |args: &[&str]| named("production", &[&["-e", "development"], args].concat());
        let ran = |mut command: Command| Production::ran(command.output().unwrap());
        let insert =
            r#"User::create(#{name: "ada", email: "a@example.com", password: "12341234"})"#;

        let before = app.records().len();
        let version = ran(overridden(&["db", "version"])).code;
        assert_eq!(version, 0);
        // The credentials are those of the environment that is named, not of the database.
        for args in &PRODUCTION_WRITES[1..] {
            for refused in [ran(development(args)), ran(overridden(args))] {
                let got = (refused.code, &*refused.error);
                assert_eq!(got, (3, "write_required"), "{args:?}: {}", refused.stderr);
            }
        }
        for args in [&["db", "rollback"][..], &["runner", "1"], &["eval", "1"]] {
            let mut command = development(&[args, &["--write"]].concat());
            command.env_remove("LOCO_ACTOR");
            let refused = ran(command);
            assert_eq!(
                (refused.code, &*refused.error),
                (3, "actor_required"),
                "{args:?}"
            );
            let mut command = development(&[args, &["--write"]].concat());
            command.env("LOCO_AUDIT_LOG", &app.dir);
            let refused = ran(command);
            assert_eq!(
                (refused.code, &*refused.error),
                (3, "audit_failed"),
                "{args:?}"
            );
        }
        // Reading needs no permission, and a console is one that reads.
        for args in [
            &["db", "status"][..],
            &["jobs", "--help"],
            &["eval", "User::count()"],
        ] {
            let read = ran(overridden(args));
            assert_eq!(read.code, 0, "{args:?}: {}", read.stderr);
        }
        for (flags, code) in [(&[][..], 3), (&["--sandbox"], 0), (&["--read-only"], 3)] {
            let flags = [&["-e", "development"], flags].concat();
            let console = app.console(&flags, &format!("{insert}\n"));
            assert_eq!(console.code, code, "{flags:?}: {}", console.stderr);
        }
        let post = app.console(
            &["-e", "development", "--sandbox"],
            "app.post(\"/api/users\", #{}).status\n",
        );
        assert_eq!(post.code, 3, "{}", post.stderr);
        assert_eq!(app.records().len(), before, "nothing was written");
        assert_eq!(app.users(), "0");

        // With both it runs and is recorded, and the database stays marked.
        for args in [
            &["db", "rollback"][..],
            &["db", "migrate"],
            &["eval", insert],
        ] {
            let done = ran(development(&[args, &["--write"]].concat()));
            assert_eq!(done.code, 0, "{args:?}: {}", done.stderr);
        }
        let records = app.records();
        assert_eq!(records.len(), before + 3, "{records:?}");
        assert_eq!(records[before]["actor"], "ada");
        assert_eq!(
            records[before]["command"],
            "db rollback --write --json --yes"
        );
        assert_eq!(app.users(), "1");
        assert_eq!(ran(development(&["db", "migrate"])).error, "write_required");
        // What never runs in production does not here.
        for args in [
            &["db", "reset"][..],
            &["db", "truncate"],
            &["db", "schema", "load"],
        ] {
            let refused = ran(development(&[args, &["--write"]].concat()));
            assert_ne!(refused.code, 0, "{args:?}");
        }
        assert_eq!(app.users(), "1");

        // No mark, as in a database of Loco 1.x: LOCO_ENV says what it is.
        let unmark = r#"sql("DELETE FROM ar_internal_metadata")"#;
        assert_eq!(app.run(&["eval", unmark, "--write"]).code, 0);
        let refused = ran(overridden(&["db", "rollback"]));
        assert_eq!(refused.error, "write_required", "{}", refused.stderr);
        assert_eq!(app.users(), "1");
        // Nothing does: it is one of development, and marked so.
        let done = ran(development(&["db", "migrate"]));
        assert_eq!(done.code, 0, "{}", done.stderr);
        let done = ran(overridden(&["db", "rollback"]));
        assert_eq!(done.code, 0, "{}", done.stderr);
    }
}

/// The start of an app in development does not migrate a database of production either, and a
/// copy of one can be made a database of development.
#[test]
fn a_start_does_not_migrate_production_under_another_name() {
    for app in Production::each("marked_start") {
        let config = app.dir.join("config");
        let yaml = std::fs::read_to_string(config.join("production.yaml")).unwrap();
        let yaml = yaml
            .replace("dangerously_truncate: true", "dangerously_truncate: false")
            .replace("dangerously_recreate: true", "dangerously_recreate: false");
        assert!(yaml.contains("auto_migrate: true"), "{yaml}");
        std::fs::write(config.join("development.yaml"), yaml).unwrap();
        assert_eq!(app.run(&["db", "rollback", "--write"]).code, 0);

        let mut start = app
            .command(&["-e", "development", "start", "--no-banner", "--json"])
            .args(["--port", "0"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // A server that did start is stopped.
        let started = std::time::Instant::now();
        while start.try_wait().unwrap().is_none() {
            if started.elapsed() > std::time::Duration::from_secs(30) {
                start.kill().unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let out = start.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(said.contains("marked `production`"), "{said}");
        let pending = |env: &str| {
            let mut command = app.command(&["db", "abort-if-pending-migrations"]);
            command.env("LOCO_ENV", env).output().unwrap().status.code()
        };
        assert_eq!(pending("production"), Some(1));

        let mut copied = app.command(&["-e", "development", "db", "migrate"]);
        copied.env("DISABLE_DATABASE_ENVIRONMENT_CHECK", "1");
        assert_eq!(copied.output().unwrap().status.code(), Some(0));
        assert_eq!(pending("production"), Some(0));
        let ran = app.run(&["-e", "development", "db", "rollback"]);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
    }
}

/// The queue's database is another one, and the only one of production.
#[test]
fn the_queue_of_production_is_guarded_too() {
    let mut stores = vec![(
        "queue_sqlite",
        "Sqlite",
        format!(
            "sqlite://{}?mode=rwc",
            scratch().join("the-queue.sqlite").display()
        ),
    )];
    if let Ok(server) = std::env::var("LOCO_TEST_POSTGRES_URL") {
        let name = format!("loco_cli_marked_queue_{}", std::process::id());
        let uri = format!("{}/{name}", server.trim_end_matches('/'));
        stores.push(("queue_postgres", "Postgres", uri));
    }
    for (name, kind, uri) in stores {
        let dir = scratch().join(name);
        let config = dir.join("config");
        std::fs::create_dir_all(&config).unwrap();
        let test = std::fs::read_to_string(example().join("config/test.yaml")).unwrap();
        for environment in ["production", "development"] {
            let own = format!("sqlite://{environment}.sqlite?mode=rwc");
            let yaml: String = test
                .replace(
                    "mode: ForegroundBlocking",
                    &format!("mode: BackgroundQueue\n\nqueue:\n  kind: {kind}\n  # {uri}"),
                )
                .lines()
                .map(|line| match line.trim_start() {
                    line if line.starts_with("uri:") => format!("  uri: \"{own}\"\n"),
                    line if line.starts_with("# ") => format!("  uri: \"{}\"\n", &line[2..]),
                    _ => format!("{line}\n"),
                })
                .collect();
            std::fs::write(config.join(format!("{environment}.yaml")), yaml).unwrap();
        }
        let app = Production {
            dir,
            uri: uri.clone(),
        };
        let ran = app.run(&["db", "prepare", "--write"]);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        let mut exists = vec![
            &["jobs", "tidy"][..],
            &["jobs", "purge"],
            &["db", "migrate"],
        ];
        exists.push(&["task", "prune_drafts"]);
        for args in exists {
            let ran = app.run(&[&["-e", "development"], args].concat());
            assert_eq!(
                (ran.code, &*ran.error),
                (3, "write_required"),
                "{args:?}: {}",
                ran.stderr
            );
        }
        // Allowed or not, it is not dropped.
        let ran = app.run(&["-e", "development", "db", "drop", "--write"]);
        assert_ne!(ran.code, 0);
        let ran = app.run(&["jobs", "tidy", "--write"]);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        let mut drop = app.command(&["-e", "development", "db", "drop", "--write"]);
        drop.env("DISABLE_DATABASE_ENVIRONMENT_CHECK", "1");
        let _ = drop.output();
    }
}

/// A `credentials edit` whose editor saves nothing and waits to be stopped.
/// It needs a terminal, which `script` gives it (Linux has it everywhere, and
/// other systems take other arguments).
#[cfg(target_os = "linux")] // `script` takes other arguments elsewhere
struct Editing {
    script: std::process::Child,
    dir: PathBuf,
    tmp: PathBuf,
    pid: String,
}

#[cfg(target_os = "linux")] // as `Editing`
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

#[cfg(target_os = "linux")] // as `Editing`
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

#[cfg(target_os = "linux")] // as `Editing`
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

/// Every `credentials` command removes what a killed `edit` left, not only the
/// one that opens an editor.
#[cfg(target_os = "linux")] // as `Editing`
#[test]
fn every_credentials_command_removes_a_leftover() {
    let name = "leftover_any";
    let dir = scratch().join(name);
    for args in [
        &["show"][..],
        &["fetch", "a"],
        &["edit", "--from-file", "in.yml"],
    ] {
        let mut killed = Editing::start(name);
        killed.stop("KILL");
        let left = killed.folders();
        assert_eq!(left.len(), 1, "nothing can clean up after SIGKILL");
        std::fs::write(dir.join("in.yml"), "a: b\n").unwrap();
        let out = Command::new(binary())
            .arg("credentials")
            .args(args)
            .current_dir(&dir)
            .env("LOCO_ENV", "test")
            .env("LOCO_CONFIG_FOLDER", dir.join("config"))
            .env("TMPDIR", dir.join("tmp"))
            .env_remove("LOCO_MASTER_KEY")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!left[0].exists(), "{args:?}: {said}");
        assert!(said.contains(left[0].to_str().unwrap()), "{args:?}: {said}");
    }
}

/// `BackgroundAsync` runs jobs inside the process, so a command that queues one
/// must not end before it.
#[test]
fn a_task_ends_after_the_jobs_it_started() {
    let dir = scratch().join("jobs");
    let config = dir.join("config");
    let seeds = dir.join("db/seeds");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::create_dir_all(&seeds).unwrap();
    for f in std::fs::read_dir(example().join("db/seeds")).unwrap() {
        let f = f.unwrap();
        std::fs::copy(f.path(), seeds.join(f.file_name())).unwrap();
    }
    let yaml = std::fs::read_to_string(example().join("config/test.yaml")).unwrap();
    let in_process = yaml
        .replace("mode: ForegroundBlocking", "mode: BackgroundAsync")
        .replace("dangerously_recreate: true", "dangerously_recreate: false")
        .replace("dangerously_truncate: true", "dangerously_truncate: false");
    assert_ne!(yaml, in_process);
    std::fs::write(config.join("test.yaml"), in_process).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(binary())
            .args(args)
            .current_dir(&dir)
            .env("LOCO_ENV", "test")
            .env("LOCO_CONFIG_FOLDER", &config)
            .env("ORM_PG_URL", "sqlite://jobs.sqlite?mode=rwc")
            .env_remove("LOCO_MASTER_KEY")
            // The stack an app's threads get: this repository's cargo config raises it.
            .env("RUST_MIN_STACK", "2097152")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "{args:?}: {stdout}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        stdout
    };
    run(&["db", "migrate"]);
    run(&["task", "seed_blog"]);
    let said = run(&["task", "reading_times"]);
    assert!(said.contains("queued 4 post(s)"), "{said}");
    let without = run(&[
        "eval",
        "sql(\"SELECT count(*) AS n FROM posts WHERE reading_minutes IS NULL\")",
        "--json",
    ]);
    assert!(without.contains("\"n\":0"), "{without}");
}

/// `eval` and the console print the first rows of a big value, and say how many
/// they left out.
#[test]
fn eval_and_console_print_a_limited_number_of_rows() {
    const ROWS: &str = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n \
                        WHERE i < 250) SELECT i FROM n ORDER BY i";
    let sql = format!("sql(\"{ROWS}\")");
    let array = "let a = []; for i in 0..150 { a.push(i); } a";
    for (source, limit, shown, more) in [
        (sql.as_str(), None, 100, 150),
        (&sql, Some("7"), 7, 243),
        (&sql, Some("0"), 250, 0),
        (&sql, Some("250"), 250, 0),
        (array, None, 100, 50),
        ("[1, 2]", None, 2, 0),
    ] {
        let mut args = vec!["eval", source];
        args.extend(limit.iter().flat_map(|n| ["--limit", n]));
        let (value, code) = json_run(&args);
        assert_eq!(code, 0, "{value}");
        assert_eq!(value["value"].as_array().unwrap().len(), shown, "{args:?}");
        assert_eq!(value["more"], more, "{args:?}");
    }

    let out = run(&["eval", &sql, "--limit", "2"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim(), "[#{i: 1}, #{i: 2}, ..]");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("248 more rows, use --limit <N>"),
        "{stderr}"
    );
    // One value is not rows.
    let out = run(&["eval", "[1, 2]"]);
    assert!(!String::from_utf8_lossy(&out.stderr).contains("--limit"));

    let out = run_with_input(&["console", "--limit", "2"], &format!("{sql}\n"));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("=> [#{i: 1}, #{i: 2}, ..]"), "{stdout}");
    assert!(stdout.contains("248 more rows, use --limit"), "{stdout}");
}

/// A copy of the example app, with a queue and a folder of its own, for the
/// commands that write files or change the database.
struct AppCopy {
    dir: PathBuf,
    uri: String,
}

impl AppCopy {
    fn new(name: &str, uri: Option<String>) -> Self {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for entry in std::fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                if entry.file_name() == "target" {
                    continue;
                }
                if entry.file_type().unwrap().is_dir() {
                    copy(&entry.path(), &to.join(entry.file_name()));
                } else {
                    std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
                }
            }
        }
        let dir = scratch().join(name);
        copy(&example(), &dir);
        let edit = |file: &str, from: &str, to: &str| {
            let text = std::fs::read_to_string(dir.join(file)).unwrap();
            assert!(text.contains(from), "{file} has no {from}");
            std::fs::write(dir.join(file), text.replace(from, to)).unwrap();
        };
        let root = env!("CARGO_MANIFEST_DIR");
        edit(
            "Cargo.toml",
            "path = \"../..\"",
            &format!("path = \"{root}\""),
        );
        edit(
            "config/test.yaml",
            "mode: ForegroundBlocking",
            "mode: BackgroundQueue\n\nqueue:\n  kind: Sqlite\n  uri: sqlite://queue.sqlite?mode=rwc",
        );
        // What the generators write their lines at.
        edit(
            "src/migrations/mod.rs",
            "m20220101_000005_sessions,",
            "m20220101_000005_sessions,\n    // inject-above (do not remove this comment)",
        );
        edit(
            "src/app.rs",
            "tasks.register(tasks::seed_blog::SeedBlog);",
            "tasks.register(tasks::seed_blog::SeedBlog);\n        // tasks-inject (do not remove)",
        );
        for tests in ["models", "requests", "tasks"] {
            std::fs::create_dir_all(dir.join("tests").join(tests)).unwrap();
            std::fs::write(dir.join("tests").join(tests).join("mod.rs"), "").unwrap();
        }
        let uri = uri.unwrap_or_else(|| "sqlite://app.sqlite?mode=rwc".to_string());
        Self { dir, uri }
    }

    /// On SQLite and, with `LOCO_TEST_POSTGRES_URL` set, on PostgreSQL in a
    /// database that does not exist yet.
    fn each(test: &str) -> Vec<Self> {
        let mut all = vec![Self::new(&format!("{test}_sqlite"), None)];
        if let Ok(server) = std::env::var("LOCO_TEST_POSTGRES_URL") {
            let server = server.trim_end_matches('/');
            let name = format!("loco_cli_{test}_{}", std::process::id());
            all.push(Self::new(
                &format!("{test}_postgres"),
                Some(format!("{server}/{name}")),
            ));
        }
        all
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(binary());
        command
            .args(args)
            .current_dir(&self.dir)
            .env("LOCO_ENV", "test")
            .env("LOCO_CONFIG_FOLDER", self.dir.join("config"))
            .env("ORM_PG_URL", &self.uri)
            // `runner` builds the script next to the program that runs it.
            .env(
                "CARGO_TARGET_DIR",
                binary().ancestors().nth(2).expect("target/debug/<name>"),
            )
            .env("EDITOR", "true")
            .env_remove("LOCO_MASTER_KEY")
            .stdin(Stdio::null());
        command
    }

    /// The object on stdout, and nothing else there.
    fn json(&self, args: &[&str]) -> (Value, i32) {
        let out = self.command(args).arg("--json").output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let command = args.join(" ");
        let value: Value = serde_json::from_str(&stdout).unwrap_or_else(|e| {
            panic!(
                "`{command}`: stdout is not one JSON object ({e}):\n{stdout}\nstderr:\n{}",
                String::from_utf8_lossy(&out.stderr)
            )
        });
        assert_eq!(
            stdout.trim_end().lines().count(),
            1,
            "`{command}`: {stdout}"
        );
        let code = out.status.code().expect("exited by signal");
        check_shape(&command, &value, code);
        (value, code)
    }
}

/// Every command: its name in `help --json`, the arguments, the exit status.
/// In order, since each row finds what the ones before it left.
const COMMANDS: &[(&str, &[&str], i32)] = &[
    ("help", &["help"], 0),
    ("version", &["version"], 0),
    ("describe", &["describe"], 0),
    ("routes", &["routes"], 0),
    ("middleware", &["middleware"], 0),
    ("config show", &["config", "show"], 0),
    ("skills", &["skills"], 0),
    ("skills", &["skills", "--check"], 0),
    ("credentials show", &["credentials", "show"], 4),
    ("credentials fetch", &["credentials", "fetch", "a.b"], 4),
    ("credentials edit", &["credentials", "edit"], 3),
    (
        "credentials edit",
        &["credentials", "edit", "--from-file", "no.yml"],
        4,
    ),
    ("db create", &["db", "create"], 0),
    ("db drop", &["db", "drop"], 0),
    // Says that it created the database.
    ("db prepare", &["db", "prepare"], 0),
    ("db status", &["db", "status"], 0),
    ("db migrate", &["db", "migrate"], 0),
    ("db version", &["db", "version"], 0),
    ("db rollback", &["db", "rollback"], 0),
    (
        "db abort-if-pending-migrations",
        &["db", "abort-if-pending-migrations"],
        1,
    ),
    ("db forward", &["db", "forward"], 0),
    ("db redo", &["db", "redo"], 0),
    ("db migrate", &["db", "migrate"], 0),
    ("db schema dump", &["db", "schema", "dump"], 0),
    ("db seed", &["db", "seed"], 0),
    ("db seed", &["db", "seed", "--from", "no/such"], 4),
    ("db fixtures load", &["db", "fixtures", "load"], 0),
    (
        "db fixtures load",
        &["db", "fixtures", "load", "--from", "no/such"],
        4,
    ),
    (
        "db migrations import",
        &["db", "migrations", "import", "--dry-run"],
        0,
    ),
    // Nothing stopped half way.
    ("db migrations repair", &["db", "migrations", "repair"], 0),
    ("db truncate", &["db", "truncate"], 0),
    ("db reset", &["db", "reset"], 0),
    // The app has no `Hooks::schema`.
    ("db schema load", &["db", "schema", "load"], 1),
    ("doctor", &["doctor", "--config"], 0),
    ("doctor", &["doctor", "--wiring"], 0),
    ("eval", &["eval", "1 + 1"], 0),
    ("eval", &["eval", "print(\"loud\")"], 0),
    ("eval", &["eval", "nope("], 2),
    ("console", &["console"], 0),
    ("runner", &["runner", "no_such_file.rs"], 4),
    // It has no object but for a failure: the prompt is another program's.
    ("dbconsole", &["dbconsole", "--mode", "nosuch"], 2),
    // `cargo test` refuses it before it compiles anything.
    ("test", &["test", "--no-such-flag"], 2),
    // Only the development server writes one.
    ("logs", &["logs"], 4),
    ("task", &["task"], 0),
    // These tasks end with a `println!`.
    ("task", &["task", "prune_drafts", "days:3"], 0),
    ("task", &["task", "reading_times"], 0),
    ("task", &["task", "no_such_task"], 4),
    ("jobs list", &["jobs", "list"], 0),
    ("jobs show", &["jobs", "show", "no-such-id"], 4),
    ("jobs cancel", &["jobs", "cancel", "--name", "NoSuchJob"], 4),
    ("jobs retry", &["jobs", "retry"], 0),
    ("jobs retry", &["jobs", "retry", "--id", "no-such-id"], 4),
    ("jobs requeue", &["jobs", "requeue"], 0),
    ("jobs tidy", &["jobs", "tidy"], 0),
    ("jobs purge", &["jobs", "purge"], 0),
    ("jobs dump", &["jobs", "dump", "--folder", "dumped"], 0),
    ("jobs import", &["jobs", "import", "--file", "no.yaml"], 4),
    (
        "generate model",
        &["generate", "model", "paper", "title:string"],
        0,
    ),
    ("destroy", &["destroy", "model", "paper"], 0),
    ("destroy", &["destroy", "model", "paper"], 4),
    (
        "generate migration",
        &["generate", "migration", "AddFooToPosts", "foo:int"],
        0,
    ),
    (
        "generate scaffold",
        &["generate", "scaffold", "memo", "title:string", "--no-auth"],
        0,
    ),
    (
        "generate controller",
        &["generate", "controller", "guides", "--no-auth"],
        0,
    ),
    ("generate task", &["generate", "task", "sweep"], 0),
    ("generate scheduler", &["generate", "scheduler"], 0),
    ("generate attachments", &["generate", "attachments"], 0),
    ("generate job", &["generate", "job", "sweep"], 0),
    (
        "generate mailer",
        &["generate", "mailer", "user", "welcome"],
        0,
    ),
    ("generate notifier", &["generate", "notifier", "comment"], 0),
    ("generate data", &["generate", "data", "city"], 0),
    (
        "generate authentication",
        &["generate", "authentication"],
        1,
    ),
    ("generate oauth", &["generate", "oauth", "google"], 0),
    (
        "generate deployment",
        &["generate", "deployment", "nginx"],
        0,
    ),
    ("generate override", &["generate", "override", "task"], 0),
    ("generate override", &["generate", "override", "no/such"], 4),
    (
        "scheduler",
        &["scheduler", "--list", "--config", "config/scheduler.yaml"],
        0,
    ),
    (
        "scheduler",
        &["scheduler", "--list", "--config", "no/such.yaml"],
        4,
    ),
    (
        "scheduler",
        &[
            "scheduler",
            "--list",
            "--config",
            "config/scheduler.yaml",
            "--name",
            "no_such",
        ],
        4,
    ),
    ("app update", &["app", "update"], 3),
    (
        "start",
        &["start", "--port", "1", "--binding", "203.0.113.1"],
        1,
    ),
    ("db drop", &["db", "drop"], 0),
];

#[test]
fn every_command_prints_one_json_object() {
    let (help, _) = json_run(&["help"]);
    let named: Vec<&str> = help["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        // It starts `cargo-watch`, a program of its own.
        .filter(|name| *name != "watch")
        .collect();
    for name in &named {
        assert!(
            COMMANDS.iter().any(|(command, ..)| command == name),
            "`{name}` has no row in COMMANDS"
        );
    }
    let help = &help;
    // The databases at the same time: each app has a folder of its own.
    std::thread::scope(|scope| {
        for app in AppCopy::each("every") {
            scope.spawn(move || {
                let mut wrong = Vec::new();
                for (name, args, want) in COMMANDS {
                    let ran = std::panic::catch_unwind(|| {
                        let (value, code) = app.json(args);
                        assert_eq!(code, *want, "`{}`: {value}", args.join(" "));
                        if code == 0 {
                            check_against_help(help, name, &value);
                        }
                    });
                    if let Err(why) = ran {
                        wrong.push(
                            why.downcast_ref::<String>()
                                .cloned()
                                .unwrap_or_else(|| format!("{args:?}")),
                        );
                    }
                }
                assert!(
                    wrong.is_empty(),
                    "{}: {} wrong:\n{}",
                    app.uri,
                    wrong.len(),
                    wrong.join("\n\n")
                );
            });
        }
    });
}

/// Arguments that cannot be used, for every command that takes any: the status and the code. What
/// they name is missing (4), or they are wrong (2). The hint and the shape are checked for each.
const BAD_ARGUMENTS: &[(&[&str], i32, &str)] = &[
    (&["routes", "--contoller", "x"], 2, "usage"),
    (&["routes", "--format", "nosuch"], 2, "usage"),
    (&["middleware", "x"], 2, "usage"),
    (&["db"], 2, "usage"),
    (&["db", "migrate", "--to", "x"], 2, "usage"),
    (&["db", "migrate", "--to", "5"], 4, "unknown_migration"),
    (&["db", "rollback", "x"], 2, "usage"),
    (&["db", "seed", "--from", "no/such"], 4, "not_found"),
    (&["db", "seed", "--dump"], 1, "no_dump"),
    (&["db", "schema", "load"], 1, "no_schema"),
    (&["start", "--port", "99999"], 2, "usage"),
    (&["start", "--port", "-5"], 2, "usage"),
    (
        &["start", "--binding", "203.0.113.1"],
        1,
        "address_unavailable",
    ),
    (&["generate", "model"], 2, "usage"),
    (
        &["generate", "model", "thing", "title:nosuchtype"],
        2,
        "invalid_field",
    ),
    (
        &["generate", "model", "thing", "a:int", "a:int"],
        2,
        "invalid_field",
    ),
    (
        &["generate", "model", "thing", "a:decimal_len:x:y"],
        2,
        "invalid_field",
    ),
    (
        &["generate", "model", "9bad", "title:string"],
        2,
        "invalid_name",
    ),
    (&["generate", "model", "thing", ":string"], 2, "usage"),
    (
        &["generate", "model", "post", "title:string"],
        1,
        "already_exists",
    ),
    (
        &["generate", "migration", "AddXToPosts", "x:nosuch"],
        2,
        "invalid_field",
    ),
    (&["generate", "migration", "../evil"], 2, "invalid_name"),
    (
        &["generate", "scaffold", "thing", "a:nosuch", "--no-auth"],
        2,
        "invalid_field",
    ),
    (&["generate", "controller", "9bad"], 2, "invalid_name"),
    (
        &["generate", "controller", "things", "9act"],
        2,
        "invalid_name",
    ),
    (
        &["generate", "controller", "posts", "archive"],
        1,
        "already_exists",
    ),
    (&["generate", "task", "../evil"], 2, "invalid_name"),
    (&["generate", "job", "9bad"], 2, "invalid_name"),
    (&["generate", "mailer", "x", "9act"], 2, "invalid_name"),
    (&["generate", "notifier", "../evil"], 2, "invalid_name"),
    (&["generate", "data", "9bad"], 2, "invalid_name"),
    (&["generate", "oauth", "../evil"], 2, "invalid_name"),
    (&["generate", "deployment", "nosuch"], 2, "usage"),
    (
        &["generate", "override", "no/such", "--info"],
        4,
        "template_not_found",
    ),
    (&["destroy", "model", "nosuch"], 4, "not_generated"),
    (&["task", "nosuch"], 4, "task_not_found"),
    (
        &["jobs", "import", "--file", "Cargo.toml"],
        2,
        "invalid_jobs_file",
    ),
    (&["jobs", "import", "--file", "src"], 2, "not_a_file"),
    (
        &["jobs", "dump", "--folder", "Cargo.toml"],
        2,
        "not_a_folder",
    ),
    (&["jobs", "list", "--limit", "x"], 2, "usage"),
    // Further back than a date goes.
    (
        &["jobs", "purge", "--max-age", "99999999999999"],
        2,
        "usage",
    ),
    (
        &["jobs", "requeue", "--from-age", "9999999999999999"],
        2,
        "usage",
    ),
    (&["scheduler", "--list"], 1, "not_configured"),
    (
        &["scheduler", "--list", "--config", "Cargo.toml"],
        2,
        "invalid_schedule",
    ),
    (&["scheduler", "--list", "--config", "src"], 2, "not_a_file"),
    (&["config", "show", "-e", "nosuch"], 4, "config_not_found"),
    (&["db", "status", "-e", "nosuch"], 4, "config_not_found"),
    (
        &["credentials", "edit", "--from-file", "no.yml"],
        4,
        "not_found",
    ),
    (
        &["credentials", "edit", "--from-file", "src"],
        2,
        "not_a_file",
    ),
    (
        &["credentials", "edit", "--from-file", "Cargo.toml"],
        2,
        "invalid_credentials",
    ),
    (&["logs", "--file", "src"], 2, "log_unreadable"),
    (&["logs", "--file", "Cargo.toml"], 2, "log_not_json"),
    (&["logs", "--since", "5"], 2, "usage"),
    (&["help", "nosuch"], 4, "unknown_command"),
    (&["app", "update", "x"], 2, "usage"),
    (&["skills", "--nosuch"], 2, "usage"),
    (&["doctor", "--config", "--wiring"], 2, "usage"),
    (&["runner", "no_such.rs"], 4, "file_not_found"),
    (&["runner", "src"], 2, "not_a_file"),
    (&["eval", "1 +"], 2, "parse_error"),
    (&["eval", "nope"], 1, "eval_failed"),
    (&["eval", "1", "--limit", "x"], 2, "usage"),
    (&["console", "--sandbox", "--write"], 2, "usage"),
    (&["dbconsole", "--mode", "nosuch"], 2, "usage"),
];

#[test]
fn bad_arguments_have_a_code_a_hint_and_status_2() {
    let app = AppCopy::new("bad_arguments", None);
    let (value, code) = app.json(&["db", "prepare"]);
    assert_eq!(code, 0, "{value}");
    let mut wrong = Vec::new();
    for (args, status, name) in BAD_ARGUMENTS {
        let ran = std::panic::catch_unwind(|| app.json(args));
        match ran {
            Ok((value, code)) if code == *status && value["error"]["code"] == *name => {}
            Ok((value, code)) => wrong.push(format!("{args:?}: {code} {value}")),
            Err(why) => wrong.push(
                why.downcast_ref::<String>()
                    .cloned()
                    .unwrap_or_else(|| format!("{args:?}")),
            ),
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    // What clap says on more than one line is in the object.
    let error = |args: &[&str]| app.json(args).0["error"].clone();
    let missing = error(&["generate", "model"]);
    assert_eq!(missing["message"], "missing: <NAME>");
    assert!(missing["hint"].as_str().unwrap().contains("generate model"));
    let near = error(&["routes", "--contoller", "x"]);
    assert!(near["hint"].as_str().unwrap().contains("`--controller`"));
    let environment = error(&["config", "show", "-e", "nosuch"]);
    assert!(environment["hint"].as_str().unwrap().contains("test"));
    // An argument of a job is not quoted.
    std::fs::write(app.dir.join("jobs.yaml"), "- \"s3cret-argument\"\n").unwrap();
    let jobs = error(&["jobs", "import", "--file", "jobs.yaml"]);
    assert_eq!(jobs["code"], "invalid_jobs_file");
    assert!(!jobs.to_string().contains("s3cret"), "{jobs}");
}

/// The app's own files are not the generator's to change.
#[test]
fn generate_formats_only_the_files_it_writes() {
    let app = AppCopy::new("generate_formats", None);
    let untidy = "\npub  const   GRID : [u8;4] = [1,0,\n                             0,1];\n";
    let own = app.dir.join("src/controllers/authors.rs");
    let controller = std::fs::read_to_string(&own).unwrap() + untidy;
    std::fs::write(&own, &controller).unwrap();

    let (value, code) = app.json(&["generate", "controller", "guides", "index", "show"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(std::fs::read_to_string(&own).unwrap(), controller);

    // What it wrote and what it changed are as rustfmt leaves them.
    for file in [
        "src/controllers/guides.rs",
        "tests/requests/guides.rs",
        "src/routes.rs",
        "tests/requests/mod.rs",
    ] {
        let checked = Command::new("rustfmt")
            .args(["--edition", "2024", "--check"])
            .stdin(std::fs::File::open(app.dir.join(file)).unwrap())
            .current_dir(&app.dir)
            .output()
            .unwrap();
        assert!(
            checked.status.success() && checked.stdout.is_empty(),
            "{file}: {}",
            String::from_utf8_lossy(&checked.stdout)
        );
    }
}

/// A command that asks no setting runs when a variable of the config is not set, and the schedule
/// is read alone.
#[test]
fn commands_without_settings_run_when_a_variable_is_not_set() {
    let app = AppCopy::new("no_settings", None);
    let config = app.dir.join("config/production.yaml");
    let mut yaml = std::fs::read_to_string(app.dir.join("config/test.yaml")).unwrap();
    yaml.push_str(
        "\nscheduler:\n  jobs:\n    sweep:\n      run: prune_drafts\n      schedule: every 5 minutes\n\
         \nsettings:\n  oauth: <%= get_env(name=\"NO_SUCH_OAUTH_SECRET\") %>\n",
    );
    std::fs::write(&config, &yaml).unwrap();
    let production = |args: &[&str]| app.json(&[args, &["-e", "production"]].concat());
    for args in [
        &["version"][..],
        &["routes"],
        &["describe"],
        &["doctor", "--wiring"],
        &["generate", "override"],
        &["generate", "task", "sweep"],
        &["destroy", "task", "sweep"],
        &["scheduler", "--list"],
    ] {
        let (value, code) = production(args);
        assert_eq!(code, 0, "{args:?}: {value}");
    }
    let (value, _) = production(&["scheduler", "--list"]);
    assert!(value.to_string().contains("prune_drafts"), "{value}");
    for args in [&["db", "status"][..], &["config", "show"]] {
        let (value, code) = production(args);
        assert_eq!(code, 1, "{args:?}: {value}");
        assert_eq!(value["error"]["code"], "missing_env_vars", "{value}");
    }
    // One in the schedule itself is missed.
    let yaml = yaml.replace("every 5 minutes", "<%= get_env(name=\"NO_SUCH_CRON\") %>");
    std::fs::write(&config, yaml).unwrap();
    let (value, _) = production(&["scheduler", "--list"]);
    assert_eq!(value["error"]["code"], "missing_env_vars", "{value}");
}

/// Lines for a file or a pipe have no colours, whatever the terminal is.
#[test]
fn a_log_that_is_no_terminal_has_no_colours() {
    let app = AppCopy::new("colours", None);
    let config = app.dir.join("config/test.yaml");
    let yaml = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, yaml.replacen("enable: false", "enable: true", 1)).unwrap();
    for terminal in ["dumb", "xterm-256color"] {
        for json in [&["--json"][..], &[]] {
            let mut command = app.command(&["start", "--binding", "203.0.113.1"]);
            command
                .args(json)
                .env("TERM", terminal)
                .env_remove("NO_COLOR");
            let out = command.output().unwrap();
            let printed = [out.stdout, out.stderr].concat();
            let printed = String::from_utf8_lossy(&printed);
            assert!(
                printed.contains("DEBUG") || printed.contains("INFO"),
                "{printed}"
            );
            assert!(
                !printed.contains('\u{1b}'),
                "{terminal} {json:?}: {printed:?}"
            );
        }
    }
}

/// SQLite says `unable to open database file`; the command says which one, and what to do.
#[test]
fn a_database_file_that_cannot_be_used_is_named() {
    let mut app = AppCopy::new("database_file", None);
    std::fs::write(
        app.dir.join("a_file"),
        "no database, just a text\n".repeat(20),
    )
    .unwrap();
    std::fs::create_dir(app.dir.join("a_folder")).unwrap();
    for (path, command) in [
        ("a_file/app.sqlite", &["db", "prepare"][..]),
        ("a_file/new/app.sqlite", &["db", "create"]),
        ("a_file/app.sqlite", &["start"]),
        ("a_file", &["db", "migrate"]),
        ("a_file", &["task", "reading_times"]),
        ("a_folder", &["db", "status"]),
    ] {
        app.uri = format!("sqlite://{path}?mode=rwc");
        let (value, code) = app.json(command);
        assert_eq!(code, 1, "{command:?}: {value}");
        let error = &value["error"];
        assert_eq!(
            error["code"], "database_file_unusable",
            "{command:?}: {value}"
        );
        let message = error["message"].as_str().unwrap();
        assert!(message.contains(&format!("`{path}`")), "{value}");
        assert!(error["hint"].as_str().unwrap().contains("`database.uri`"));
    }
}

/// What Tera says about a config starts with `error: ` and names the template by a word of ours.
#[test]
fn an_error_of_the_config_says_error_once_and_names_the_file() {
    let app = AppCopy::new("config_errors", None);
    let config = app.dir.join("config/test.yaml");
    let yaml = std::fs::read_to_string(&config).unwrap();
    for tag in [
        "<%= nosuch %>",
        "<%= nofn() %>",
        "<%= \"x\" | nofilter %>",
        "<%= 1 + %>",
        "<%= credential(name=\"no.such\") %>",
        "<%= get_env(name=\"HOME\") | int %>",
    ] {
        std::fs::write(&config, format!("{yaml}\nsettings:\n  a: {tag}\n")).unwrap();
        let out = app.command(&["config", "show"]).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(said.matches("error: ").count(), 1, "{tag}: {said}");
        assert!(said.contains("test.yaml:"), "{tag}: {said}");
        assert!(!said.contains("__loco"), "{tag}: {said}");
    }
}

/// A task asks once whether Loco 1.x migrated the database, and nothing else of its catalog.
#[test]
fn a_task_looks_once_for_the_records_of_1_x() {
    let app = AppCopy::new("looks_once", None);
    let config = app.dir.join("config/test.yaml");
    let yaml = std::fs::read_to_string(&config).unwrap();
    let yaml = yaml
        .replacen("enable: false", "enable: true", 1)
        .replace("enable_logging: false", "enable_logging: true");
    std::fs::write(&config, yaml).unwrap();
    assert_eq!(app.json(&["db", "prepare"]).1, 0);
    let mut command = app.command(&["task", "reading_times"]);
    let out = command
        .env("RUST_LOG", "loco_rs::db=debug")
        .output()
        .unwrap();
    let log = [out.stdout, out.stderr].concat();
    let log = String::from_utf8_lossy(&log);
    let looks = log.matches(" sql=SELECT 1 FROM sqlite_master").count();
    assert_eq!(looks, 1, "{log}");
}

/// A listing that grows with the app's use ends somewhere and says so.
#[test]
fn listings_say_that_they_left_something_out() {
    let app = AppCopy::new("listings", None);
    let log: String = (0..150)
        .map(|n| format!("{{\"level\":\"INFO\",\"n\":{n}}}\n"))
        .collect();
    std::fs::write(app.dir.join("app.jsonl"), log).unwrap();
    let logs = |more: &[&str]| {
        let (value, code) = app.json(&[&["logs", "--file", "app.jsonl"], more].concat());
        assert_eq!(code, 0, "{value}");
        let logs = value["logs"].as_array().unwrap();
        (logs[0]["n"].clone(), logs.len(), value["more"].clone())
    };
    assert_eq!(logs(&[]), (50.into(), 100, 50.into()));
    assert_eq!(logs(&["--limit", "3"]), (147.into(), 3, 147.into()));
    assert_eq!(logs(&["--limit", "0"]), (0.into(), 150, 0.into()));
    let out = app
        .command(&["logs", "--file", "app.jsonl", "--limit", "3"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).lines().count(), 3);
    assert!(String::from_utf8_lossy(&out.stderr).contains("147 older"));

    assert_eq!(app.json(&["db", "prepare"]).1, 0);
    let job = |n| {
        format!("- {{id: j{n}, name: Job, task_data: {{}}, status: queued, run_at: \"2024-01-01T00:00:00Z\"}}\n")
    };
    std::fs::write(
        app.dir.join("jobs.yaml"),
        (0..4).map(job).collect::<String>(),
    )
    .unwrap();
    let (value, code) = app.json(&["jobs", "import", "--file", "jobs.yaml"]);
    assert_eq!(code, 0, "{value}");
    for (limit, shown, more) in [("3", 3, 1), ("4", 4, 0), ("0", 4, 0)] {
        let (value, _) = app.json(&["jobs", "list", "--limit", limit]);
        assert_eq!(value["jobs"].as_array().unwrap().len(), shown, "{value}");
        assert_eq!(value["more"], more, "{value}");
    }
}

/// `--help` is a command like the others: `routes --help --json` answers as
/// `help routes --json`, and so does a missing subcommand.
#[test]
fn help_is_json_too() {
    for args in [
        &["routes", "--help"][..],
        &["--help"],
        &["db", "--help"],
        &["--version"],
    ] {
        let (_, code) = json_run(args);
        assert_eq!(code, 0, "{args:?}");
    }
    let (value, _) = json_run(&["db", "migrate", "--help"]);
    let commands = value["commands"].as_array().unwrap();
    assert_eq!(commands.len(), 1, "{value}");
    assert_eq!(commands[0]["name"], "db migrate");
    let args: Vec<&str> = commands[0]["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert!(args.contains(&"verbose"), "{args:?}");
    let environment = value["global_args"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "environment")
        .unwrap();
    assert_eq!(environment["default"][0], "development");
}

/// What a program that a command runs prints is a field, not loose text.
#[test]
fn a_runner_script_prints_into_the_object() {
    let app = AppCopy::new("runner", None);
    let (value, code) = app.json(&["runner", "println!(\"one\"); println!(\"two\")"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["output"], serde_json::json!(["one", "two"]));
    let (value, code) = app.json(&["runner", "println!(\"one\"); std::process::exit(7)"]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["error"]["code"], "runner_failed", "{value}");

    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut command = app.command(&["runner", "println!(\"one\")"]);
    let child = command.stdout(writer).stderr(Stdio::piped()).spawn();
    drop(command);
    let out = child.unwrap().wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(141), "{said}");
    assert!(!said.contains("panicked"), "{said}");
}

/// Whether there is a next step to name, a command that cannot reach its
/// database names it.
#[test]
fn a_database_that_is_down_has_a_hint() {
    let uri = "postgres://loco:loco@127.0.0.1:9/nope".to_string();
    let app = AppCopy::new("down", Some(uri));
    let config = app.dir.join("config/test.yaml");
    let yaml = std::fs::read_to_string(&config).unwrap();
    let yaml = yaml.replace("connect_timeout: 5000", "connect_timeout: 300");
    std::fs::write(&config, yaml).unwrap();
    for args in [
        &["db", "status"][..],
        &["eval", "1"],
        &["task", "prune_drafts"],
    ] {
        let (value, code) = app.json(args);
        assert_eq!(code, 1, "{args:?}: {value}");
        assert_eq!(value["error"]["code"], "database_unreachable", "{value}");
        assert!(value["error"]["hint"].is_string(), "{args:?}: {value}");
    }
    // These read the app, not its database.
    for args in [
        &["version"][..],
        &["routes"],
        &["middleware"],
        &["describe"],
        &["skills"],
        &["doctor", "--config"],
        &["doctor", "--wiring"],
        &["generate", "task", "sweep"],
        &["destroy", "task", "sweep"],
        &["generate", "deployment", "docker"],
    ] {
        let (value, code) = app.json(args);
        assert_eq!(code, 0, "{args:?}: {value}");
    }
}

/// The same for the queue, and `doctor` does not call it "not configured".
#[test]
fn a_queue_that_is_down_has_a_hint() {
    let app = AppCopy::new("queue_down", None);
    let config = app.dir.join("config/test.yaml");
    let yaml = std::fs::read_to_string(&config).unwrap();
    let ours = "kind: Sqlite\n  uri: sqlite://queue.sqlite?mode=rwc";
    assert!(yaml.contains(ours), "{yaml}");
    let mut queues = vec![
        (
            "kind: Postgres\n  uri: postgres://loco:s3cret@127.0.0.1:9/jobs\n  connect_timeout: 300"
                .to_string(),
            "postgres://127.0.0.1:9/jobs",
            "start the queue's server",
        ),
        (
            "kind: Sqlite\n  uri: sqlite://no/folder/queue.sqlite?mode=rwc".to_string(),
            "sqlite://no/folder/queue.sqlite",
            "check that the folder of the file exists",
        ),
    ];
    if let Ok(server) = std::env::var("LOCO_TEST_POSTGRES_URL") {
        let server = server.trim_end_matches('/');
        queues.push((
            format!("kind: Postgres\n  uri: {server}/loco_cli_no_such_database"),
            "/loco_cli_no_such_database",
            "create the queue's database",
        ));
    }
    for (queue, at, hint) in queues {
        std::fs::write(&config, yaml.replace(ours, &queue)).unwrap();
        for args in [&["jobs", "list"][..], &["jobs", "tidy"], &["eval", "1"]] {
            let (value, code) = app.json(args);
            assert_eq!(code, 1, "{args:?}: {value}");
            let error = &value["error"];
            assert_eq!(error["code"], "queue_unreachable", "{args:?}: {value}");
            assert!(error["message"].as_str().unwrap().contains(at), "{value}");
            assert!(error["hint"].as_str().unwrap().starts_with(hint), "{value}");
            assert!(!value.to_string().contains("s3cret"), "{value}");
        }
    }
}

#[test]
fn an_import_names_the_file_it_cannot_find() {
    let app = AppCopy::new("import_missing", None);
    let (value, code) = app.json(&["jobs", "import", "--file", "no.yaml"]);
    assert_eq!(code, 4, "{value}");
    assert_eq!(value["error"]["code"], "not_found", "{value}");
    let message = value["error"]["message"].as_str().unwrap();
    assert!(message.contains("`no.yaml`"), "{value}");
}

/// What is left undone is said, and `db status` fails on a migration that
/// stopped half way, which blocks every other one.
#[test]
fn rollback_and_status_say_what_is_wrong() {
    for app in AppCopy::each("rollback") {
        let said = |args: &[&str]| {
            let (value, code) = app.json(args);
            (value.to_string(), code)
        };
        if app.uri.starts_with("sqlite:") {
            let (text, code) = said(&["db", "status"]);
            assert_eq!(code, 1, "{text}");
            assert!(text.contains("db prepare"), "{text}");
            assert!(!app.dir.join("app.sqlite").exists(), "`status` made it");
        }
        assert_eq!(said(&["db", "prepare"]).1, 0);
        assert_eq!(said(&["db", "down"]).1, 2, "`down` is no command");

        let (text, code) = said(&["db", "rollback", "2"]);
        assert_eq!((text.matches("reverted").count(), code), (2, 0), "{text}");
        assert!(!text.contains("Nothing"), "{text}");
        let (text, code) = said(&["db", "rollback", "50"]);
        assert_eq!(code, 0, "{text}");
        let reverted = text.matches("reverted").count();
        assert!(
            text.contains(&format!("Rolled back {reverted} of the 50 migrations")),
            "{text}"
        );
        for command in ["rollback", "redo"] {
            let (text, code) = said(&["db", command]);
            assert_eq!(code, 0, "{text}");
            assert!(text.contains("Nothing to roll back"), "{command}: {text}");
        }

        // As in Rails, a migration without a file is no failure.
        assert_eq!(said(&["db", "migrate"]).1, 0);
        let sql = |text: &str| {
            let (value, code) = app.json(&["eval", "--write", &format!("sql({text:?})")]);
            assert_eq!(code, 0, "{value}");
        };
        sql("INSERT INTO schema_migrations (version, name, applied_at) \
             VALUES ('20200101000000', 'gone', '2020-01-01 00:00:00')");
        let (text, code) = said(&["db", "status"]);
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("NO FILE"), "{text}");
        sql("DELETE FROM schema_migrations WHERE version = '20200101000000'");
        sql(
            "UPDATE schema_migrations SET dirty = TRUE, completed_operations = 1 \
             WHERE version = (SELECT MAX(version) FROM schema_migrations)",
        );
        let (value, code) = app.json(&["db", "status"]);
        assert_eq!(code, 1, "{value}");
        assert_eq!(value["error"]["code"], "migration_dirty", "{value}");
        let hint = value["error"]["hint"].as_str().unwrap();
        assert!(hint.contains("repair"), "{hint}");
    }
}

/// Rails' `db:migrate VERSION=x`, `db:migrate:up`, `:down` and `:reset`,
/// `db:forward`, `db:version` and `db:abort_if_pending_migrations`.
#[test]
fn migrations_run_to_a_version_and_one_at_a_time() {
    for app in AppCopy::each("versions") {
        // The versions that are applied, from `db status`.
        let applied = || -> Vec<String> {
            let (value, code) = app.json(&["db", "status"]);
            assert_eq!(code, 0, "{value}");
            let table = value["output"].as_array().unwrap().iter();
            table
                .flat_map(|text| text.as_str().unwrap().lines())
                .filter_map(|line| {
                    let mut words = line.split_whitespace();
                    (words.next() == Some("up")).then(|| words.next().unwrap().to_string())
                })
                .collect()
        };
        let run = |args: &[&str], status: i32| {
            let (value, code) = app.json(args);
            assert_eq!(code, status, "{args:?}: {value}");
            value.to_string()
        };
        let current = || {
            let text = run(&["db:version"], 0);
            let digits = text.split("Current version: ").nth(1).unwrap();
            digits
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        };
        run(&["db", "prepare"], 0);
        let all = applied();
        assert!(all.len() >= 3, "{all:?}");
        let last = all.len() - 1;
        assert_eq!(current(), all[last]);
        run(&["db:abort_if_pending_migrations"], 0);

        // Down to a version, and up to one.
        let version = |i: usize| format!("VERSION={}", all[i]);
        run(&["db:migrate", &version(0)], 0);
        assert_eq!(applied(), all[..1]);
        assert_eq!(current(), all[0]);
        let text = run(&["db:abort_if_pending_migrations"], 1);
        assert!(
            text.contains(&all[1]) && text.contains("db migrate"),
            "{text}"
        );
        run(&["db:migrate", &version(1)], 0);
        assert_eq!(applied(), all[..2]);

        // One migration, whatever else is pending.
        run(&["db:migrate:up", &version(last)], 0);
        run(&["db:migrate:down", &version(last)], 0);
        assert_eq!(applied(), all[..2]);
        let text = run(&["db:migrate:down", &version(last)], 0);
        assert!(text.contains("is not applied"), "{text}");
        let text = run(&["db:migrate:up", &version(0)], 0);
        assert!(text.contains("already applied"), "{text}");
        for command in ["db:migrate", "db:migrate:up", "db:migrate:down"] {
            let text = run(&[command, "VERSION=77"], 4);
            assert!(text.contains("db status"), "{text}");
        }
        run(&["db:migrate:up"], 2);

        run(&["db:forward"], 0);
        assert_eq!(applied(), all[..3]);
        run(&["db:forward", "STEP=500"], 0);
        assert_eq!(applied(), all);
        let text = run(&["db:forward"], 0);
        assert!(text.contains("Nothing to apply"), "{text}");

        run(&["db:migrate", "VERSION=0"], 0);
        assert_eq!(applied(), Vec::<String>::new());
        assert_eq!(current(), "0");
        run(&["db:migrate:reset"], 0);
        assert_eq!(applied(), all);
        let (value, _) = app.json(&["eval", "User::count()"]);
        assert_eq!(
            value["value"], 0,
            "`db:migrate:reset` does not seed: {value}"
        );
    }
}

/// Before the first migration it is the database that is missing, not one table.
#[test]
fn a_database_without_tables_is_not_prepared() {
    use std::io::{BufRead, BufReader};
    let commands = [
        &["db", "seed", "--from", "db/seeds"][..],
        &["task", "reading_times"],
        &["eval", "User::count()"],
    ];
    for app in AppCopy::each("not_prepared") {
        assert_eq!(app.json(&["db", "create"]).1, 0);
        for args in commands {
            let (value, code) = app.json(args);
            let error = &value["error"];
            assert_eq!(code, 1, "{value}");
            assert_eq!(error["code"], "database_not_prepared", "{value}");
            assert!(
                error["message"].as_str().unwrap().contains("not prepared"),
                "{value}"
            );
            assert!(
                error["hint"]
                    .as_str()
                    .unwrap()
                    .contains("cargo loco db prepare"),
                "{value}"
            );
        }
        // What needs no table runs.
        assert_eq!(app.json(&["eval", "1 + 1"]).1, 0);
        assert_eq!(app.json(&["task"]).1, 0);

        let jobs = "jobs:\n  drafts:\n    run: prune_drafts\n    schedule: 0 0 1 1 *\n";
        std::fs::write(app.dir.join("jobs.yaml"), jobs).unwrap();
        let config = app.dir.join("config/test.yaml");
        let yaml = std::fs::read_to_string(&config).unwrap();
        let logged = yaml.replacen("enable: false", "enable: true", 1);
        std::fs::write(&config, logged).unwrap();
        let mut scheduler = app
            .command(&["scheduler", "--config", "jobs.yaml"])
            .env("RUST_LOG", "warn")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let lines = BufReader::new(scheduler.stdout.take().unwrap()).lines();
        let (sender, said) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let _ = sender.send(line);
            }
        });
        let mut found = false;
        while let Ok(line) = said.recv_timeout(std::time::Duration::from_secs(20)) {
            if line.contains("cargo loco db prepare") {
                found = true;
                break;
            }
        }
        scheduler.kill().unwrap();
        scheduler.wait().unwrap();
        assert!(found, "the scheduler said nothing");
        std::fs::write(&config, yaml).unwrap();

        // One table that is missing later is named as it is.
        assert_eq!(app.json(&["db", "prepare"]).1, 0);
        let drop = "sql(\"DROP TABLE comments\")";
        assert_eq!(app.json(&["eval", "--write", drop]).1, 0);
        let (value, code) = app.json(&["eval", "sql(\"SELECT * FROM comments\")"]);
        assert_eq!(code, 1, "{value}");
        assert_ne!(value["error"]["code"], "database_not_prepared", "{value}");
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("comments"),
            "{value}"
        );
    }
}

/// As in Rails, `db create` says what it did, and a database that is there is no error.
#[test]
fn a_database_is_created_once() {
    for app in AppCopy::each("create") {
        for says in ["Created database", "already exists"] {
            let out = app.command(&["db", "create"]).output().unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            assert_eq!(out.status.code(), Some(0), "{text}");
            assert!(text.contains(says), "{text}");
        }
        for (before, created) in [(None, false), (Some("drop"), true)] {
            if let Some(command) = before {
                assert_eq!(app.json(&["db", command]).1, 0);
            }
            let (value, code) = app.json(&["db", "create"]);
            assert_eq!((value["created"].as_bool(), code), (Some(created), 0));
        }
    }
}

/// An agent often has a terminal nobody types at.
#[test]
#[cfg(target_os = "linux")] // `script` takes other arguments elsewhere
fn json_never_prompts_on_a_terminal() {
    if Command::new("script").arg("--version").output().is_err() {
        eprintln!("skipped: no `script` to make a terminal with");
        return;
    }
    let app = AppCopy::new("terminal", None);
    app.json(&["db", "prepare"]);
    for (args, hint) in [("console", "eval"), ("credentials edit", "--from-file")] {
        let command = format!("{} {args} --json", binary().display());
        let out = Command::new("timeout")
            .args(["60", "script", "-qec", &command, "/dev/null"])
            .envs(
                app.command(&[])
                    .get_envs()
                    .filter_map(|(k, v)| Some((k.to_owned(), v?.to_owned()))),
            )
            .current_dir(&app.dir)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(3), "{args}: {text}");
        let object = text.lines().find(|l| l.starts_with('{'));
        let value: Value = serde_json::from_str(object.expect("an object").trim()).unwrap();
        assert_eq!(value["error"]["code"], "needs_confirmation", "{text}");
        assert!(text.contains(hint), "{text}");
    }
}

/// Before `db prepare`: `routes` needs no database, and `doctor` names the
/// command that makes one, also in an app with no `Cargo.lock`.
#[test]
fn a_database_that_was_never_prepared_is_named_by_doctor() {
    for app in AppCopy::each("unprepared") {
        let lock = app.dir.join("Cargo.lock");
        if lock.exists() {
            std::fs::remove_file(&lock).unwrap();
        }
        let (value, code) = app.json(&["routes"]);
        assert_eq!(code, 0, "{value}");
        let (value, code) = app.json(&["doctor"]);
        assert_eq!(code, 1, "{value}");
        let hint = value["error"]["hint"]
            .as_str()
            .unwrap_or_else(|| panic!("{value}"));
        assert!(hint.contains("cargo loco db prepare"), "{value}");
        let out = app.command(&["doctor"]).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("cargo loco db prepare"), "{text}");
        assert!(text.contains("cargo generate-lockfile"), "{text}");
        let (value, code) = app.json(&["db", "prepare"]);
        assert_eq!(code, 0, "{value}");
        let out = app.command(&["doctor"]).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(!text.contains("db prepare"), "{text}");
    }
}

/// `doctor` says what is wrong with the database once, and not that the checks after it found no
/// connection in the pool.
#[test]
fn doctor_says_once_that_the_database_is_missing_empty_or_down() {
    let doctor = |app: &AppCopy, cause: &str| {
        let out = app.command(&["doctor"]).output().unwrap();
        assert_eq!(out.status.code(), Some(1));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(!text.contains("pool"), "{text}");
        let about: Vec<_> = text.lines().filter(|line| line.contains(cause)).collect();
        assert_eq!(about.len(), 1, "{text}");
        for other in ["migrations:", "models:", "rights:", "queue"] {
            assert!(!text.contains(other), "{other} {text}");
        }
        about[0].to_string()
    };
    for mut app in AppCopy::each("doctor_missing") {
        // The queue is in the same state: `db prepare` makes both.
        let line = doctor(&app, "does not exist");
        assert!(line.contains("`cargo loco db prepare`"), "{line}");
        let (value, code) = app.json(&["db", "create"]);
        assert_eq!(code, 0, "{value}");
        let line = doctor(&app, "never prepared");
        assert!(line.contains("`cargo loco db prepare`"), "{line}");
        assert_eq!(app.json(&["db", "prepare"]).1, 0);
        let out = app.command(&["doctor"]).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("migrations: all applied"), "{text}");
        let queue = app.dir.join("queue.sqlite");
        assert!(queue.exists());
        assert_eq!(app.json(&["db", "drop"]).1, 0);
        // A server that is down is another cause, and has no such advice.
        app.uri = "postgres://x:x@127.0.0.1:1/app".to_string();
        let out = app.command(&["doctor"]).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(text.matches("could not connect").count(), 1, "{text}");
        assert!(!text.contains("the pool"), "{text}");
    }
}

#[test]
fn a_port_in_use_is_named_and_nothing_claims_to_listen() {
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = other.local_addr().unwrap().port().to_string();
    let args = [
        "start",
        "-e",
        "production",
        "--binding",
        "127.0.0.1",
        "--port",
        &port,
    ];
    let (code, said) = production("port", PRODUCTION, SESSION_SECRET, &args);
    assert_eq!(code, Some(1), "{said}");
    assert!(!said.contains("listening on"), "{said}");
    assert!(said.contains(&format!("127.0.0.1:{port}")), "{said}");
    assert!(said.contains("--port"), "{said}");
}

/// `cargo loco <command> | head -1`: a reader that has gone away is no failure
/// of the command, and no panic, whoever printed the line.
#[test]
fn every_command_survives_a_closed_pipe() {
    let mut wrong = Vec::new();
    for how in ["text", "json", "stderr too"] {
        let app = AppCopy::new(&format!("pipe_{}", how.replace(' ', "_")), None);
        for (name, args, want) in COMMANDS {
            let (reader, writer) = std::io::pipe().unwrap();
            drop(reader);
            let mut command = app.command(args);
            if how == "json" {
                command.arg("--json");
            }
            // `2>&1 | head -1`
            if how == "stderr too" {
                command.stderr(writer.try_clone().unwrap());
            } else {
                command.stderr(Stdio::piped());
            }
            let child = command.stdout(writer).spawn();
            // The command's own end of the pipe goes with it.
            drop(command);
            let out = child.unwrap().wait_with_output().unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            let code = out.status.code();
            // The app's own `println!` ends its program, as `SIGPIPE` would.
            let own_print = how != "json" && ["task", "runner"].contains(name);
            if said.contains("panicked") || code != Some(*want) && !(own_print && code == Some(141))
            {
                wrong.push(format!("{args:?} {how}: {:?}\n{said}", out.status));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
