use std::{
    collections::HashMap,
    io::{Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::Output,
    sync::{
        atomic::{AtomicU16, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use duct::cmd;
use loco::{
    generator::{executer::FileSystem, Generator},
    settings,
    wizard::{self, AssetsOption, BackgroundOption, DBOption},
    OS,
};

// when running locally set LOCO_DEV_MODE_PATH=<to local loco path>
#[rstest::rstest]
// Serialized: every combo builds into one shared CARGO_TARGET_DIR (see
// test_combination), so the heavy end-to-end cases must not run concurrently.
#[serial_test::serial]
// lightweight service
#[case(DBOption::None, AssetsOption::None, BackgroundOption::Async)]
// REST API
#[case(DBOption::Sqlite, AssetsOption::None, BackgroundOption::Async)]
// SaaS, serverside
#[case(DBOption::None, AssetsOption::Serverside, BackgroundOption::Async)]
// SaaS, clientside (no db)
#[case(DBOption::None, AssetsOption::Clientside, BackgroundOption::Async)]
// full-stack SPA: db + clientside — the flagship `generate scaffold` path
// (typed backend DTO+controller + React Query hooks/pages + routes injection)
#[case(DBOption::Sqlite, AssetsOption::Clientside, BackgroundOption::Async)]
// full-stack SPA with a SQLite queue backend (-> worker feature)
#[case(
    DBOption::Sqlite,
    AssetsOption::Clientside,
    BackgroundOption::QueueSqlite
)]
// Inertia pages, without and with a database
#[case(DBOption::None, AssetsOption::Inertia, BackgroundOption::Async)]
#[case(DBOption::Sqlite, AssetsOption::Inertia, BackgroundOption::Async)]
fn test_starter_combinations(
    #[case] db: DBOption,
    #[case] asset: AssetsOption,
    #[case] background: BackgroundOption,
) {
    test_combination(db, asset, background, true, false);
}

/// Serverside + `--embedded-assets`: templates are compiled into the binary and
/// served by a different view engine than the on-disk one. That engine has its
/// own constructor path, so the combination needs a real end-to-end build —
/// settings-level assertions alone let a non-compiling app ship.
#[rstest::rstest]
#[serial_test::serial]
fn test_embedded_assets_serverside_builds() {
    test_combination(
        DBOption::Sqlite,
        AssetsOption::Serverside,
        BackgroundOption::Async,
        false,
        true,
    );
}

/// Cargo warns on every build about a profile that names a package the app does
/// not have.
#[rstest::rstest]
#[case(DBOption::None)]
#[case(DBOption::Sqlite)]
#[case(DBOption::Postgres)]
fn every_profile_names_a_package_of_the_app(#[case] db: DBOption) {
    let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
    let selections = wizard::Selections {
        db,
        background: BackgroundOption::Async,
        asset: AssetsOption::None,
    };
    let mut settings = settings::Settings::from_wizard("profiles", &selections, OS::default());
    if std::env::var_os("LOCO_DEV_MODE_PATH").is_none() {
        settings.loco_version_text = format!(
            r#"version="*", path="{}""#,
            concat!(env!("CARGO_MANIFEST_DIR"), "/..").replace('\\', "/")
        );
    }
    let files = FileSystem::new(&PathBuf::from("base_template"), &dir.root);
    Generator::new(Arc::new(files), settings).run().unwrap();

    // The plan of the build, warnings included, without building.
    let plan = cmd!("cargo", "build", "--unit-graph", "-Zunstable-options")
        .dir(&dir.root)
        .env("RUSTC_BOOTSTRAP", "1")
        .stdout_null()
        .stderr_capture()
        .unchecked()
        .run()
        .unwrap();
    let messages = String::from_utf8_lossy(&plan.stderr);
    assert!(plan.status.success(), "{messages}");
    assert!(
        !messages.contains("did not match any packages"),
        "{messages}"
    );
}

fn test_combination(
    db: DBOption,
    asset: AssetsOption,
    background: BackgroundOption,
    test_generator: bool,
    embedded_assets: bool,
) {
    let _serialized = super::one_at_a_time();

    let test_dir = tree_fs::TreeBuilder::default().drop(true);

    let executor = FileSystem::new(&PathBuf::from("base_template"), &test_dir.root);

    let wizard_selection = wizard::Selections {
        db: db.clone(),
        background,
        asset: asset.clone(),
    };
    let settings = if embedded_assets {
        settings::Settings::from_wizard_checked(
            "test-loco-template",
            &wizard_selection,
            OS::default(),
            true,
        )
        .expect("serverside + embedded assets is a valid combination")
    } else {
        settings::Settings::from_wizard("test-loco-template", &wizard_selection, OS::default())
    };

    // Resolve `loco-rs` from this checkout unless the caller points elsewhere
    // with `LOCO_DEV_MODE_PATH`, so a run never falls back to crates.io.
    let mut settings = settings;
    if std::env::var_os("LOCO_DEV_MODE_PATH").is_none() {
        settings.loco_version_text = format!(
            r#"version="*", path="{}""#,
            concat!(env!("CARGO_MANIFEST_DIR"), "/..").replace('\\', "/")
        );
    }

    let res = Generator::new(Arc::new(executor), settings.clone()).run();
    assert!(res.is_ok());

    let mut env_map: HashMap<_, _> = std::env::vars().collect();
    env_map.insert("RUSTFLAGS".into(), "-D warnings".into());
    // This repository raises it for its own tests; an app has the default.
    env_map.remove("RUST_MIN_STACK");
    env_map.insert("DB_CONNECT_TIMEOUT".into(), "2000".into());
    env_map.insert("DB_IDLE_TIMEOUT".into(), "2000".into());
    env_map.insert("CARGO_INCREMENTAL".into(), "0".into());
    env_map.insert("CARGO_PROFILE_DEV_DEBUG".into(), "0".into());
    env_map.insert(
        "CARGO_TARGET_DIR".into(),
        super::shared_target().to_string_lossy().into_owned(),
    );

    let test_dir_root = test_dir.root.clone();
    let tester = Tester {
        dir: test_dir.root,
        env_map,
    };

    tester
        .run_clippy()
        .expect("run clippy after create new project");

    tester
        .run_test()
        .expect("run test after create new project");

    // The skill files that describe the app are templates here and written from
    // the compiled app by `cargo loco skills`: both have to say the same.
    tester
        .run_skills_check()
        .expect("the shipped skill files describe the new project");

    // Compiling is not the same as running. Boot the app and make it answer.
    //
    // Clientside apps are excluded: their spa middleware is `must_exist`
    // against `frontend/dist`, which only exists after a frontend build, so a
    // freshly generated one refuses to start by design. That leaves the
    // clientside boot path uncovered here.
    if asset != AssetsOption::Clientside {
        let db_url = sqlite_url(&test_dir_root.join("production.sqlite"));
        let queue_url = sqlite_url(&test_dir_root.join("production_queue.sqlite"));

        tester.run_boot("development", &[], &[]);

        // Production is the environment nobody exercises locally, and the one
        // whose config takes no defaults — so this also proves those variables
        // are the ones the config actually asks for.
        let urls = [("DATABASE_URL", &*db_url), ("QUEUE_URL", &*queue_url)];
        tester.run_boot("production", &[&urls, PRODUCTION].concat(), &[]);
    }

    if embedded_assets {
        tester.check_embedded();
    }

    if test_generator {
        // Generate controller
        tester.run_generate(&vec!["controller", "notes_api", "create_note", "get_note"]);

        // Generate Task
        tester.run_generate(&vec!["task", "list_users"]);

        // Generate Scheduler
        tester.run_generate(&vec!["scheduler"]);

        // Generate a job (background jobs are always enabled)
        tester.run_generate(&vec!["job", "cleanup"]);

        if settings.mailer {
            // Generate Mailer
            tester.run_generate(&vec!["mailer", "user_mailer"]);
        }

        // Generate deployment nginx
        tester.run_generate(&vec!["deployment", "nginx"]);

        // Generate deployment docker
        tester.run_generate(&vec!["deployment", "docker"]);

        // Generate data
        tester.run_generate(&vec!["data", "stocks"]);

        if db.enable() {
            // Generate Model
            if !settings.auth {
                tester.run_generate(&vec!["model", "users", "name:string", "email:string"]);
            }
            tester.run_generate(&vec!["model", "movies", "title:string", "user:references"]);

            // Generate Scaffold
            tester.run_generate(&vec![
                "scaffold",
                "movies_api",
                "title:string",
                "user:references",
            ]);

            // ...and its public counterpart. `--no-auth` removes an argument
            // from five handler signatures; only generating it proves it still
            // compiles, and only requesting it proves the routes are public.
            tester.run_generate(&vec![
                "scaffold",
                "public_notes",
                "title:string",
                "--no-auth",
            ]);

            // Generate CreatePosts migration
            tester.run_generate_migration(&vec![
                "CreatePosts",
                "title:string",
                "movies:references",
            ]);

            // Generate AddNameAndAgeToUsers migration
            tester.run_generate_migration(&vec![
                "AddNameAndAgeToUsers",
                "first_name:string",
                "age:int",
            ]);

            // Generate AddNameAndAgeToUsers migration
            tester.run_generate_migration(&vec![
                "RemoveNameAndAgeFromUsers",
                "first_name:string",
                "age:int",
            ]);

            // Generate AddUserRefToPosts migration
            tester.run_generate_migration(&vec!["AddUserRefToPosts", "users:references"]);

            // Generate a join-table migration. It must join two tables that
            // actually exist: `groups` was never generated, so the join table
            // carried a foreign key to a missing table. SQLite only checks
            // that on write, and nothing here ever deleted a row — until the
            // `user:delete` task did, and every case failed with
            // `no such table: main.groups`.
            tester.run_generate_migration(&vec!["CreateJoinTableUsersAndMovies", "count:int"]);

            // Everything above proves generated code compiles and its tests
            // pass. It does not prove the app *serves* any of it: the boot
            // above ran before the generators, so no generated route existed
            // yet. Boot once more and request them.
            //
            // These two assertions are the documented behaviour of a
            // scaffolded resource, and both had been documented wrongly:
            // authenticated by default (the tutorial's own curl examples
            // returned 401 while claiming 200), and a paginated page envelope
            // (the tutorial showed a bare array).
            if asset != AssetsOption::Clientside {
                let routes = if asset == AssetsOption::Inertia {
                    // A visitor is sent to sign in; the public pages answer
                    // with the page object in the HTML.
                    [
                        RouteCheck {
                            path: "/movies_apis",
                            accept: "text/html",
                            status: 303,
                            body_contains: &[],
                        },
                        RouteCheck {
                            path: "/public_notes",
                            accept: "text/html",
                            status: 200,
                            // `/` is escaped in the page object.
                            body_contains: &[
                                r#""component":"public_notes\/Index""#,
                                "\"results\"",
                                "\"total_items\"",
                            ],
                        },
                    ]
                } else {
                    [
                        RouteCheck {
                            path: "/api/movies_apis",
                            accept: "*/*",
                            status: 401,
                            body_contains: &[],
                        },
                        RouteCheck {
                            path: "/api/public_notes",
                            accept: "*/*",
                            status: 200,
                            body_contains: &[
                                "\"results\"",
                                "\"pagination\"",
                                "\"page\"",
                                "\"page_size\"",
                                "\"total_pages\"",
                                "\"total_items\"",
                            ],
                        },
                    ]
                };
                tester.run_boot("development", &[], &routes);
            }
        }
    }
}

#[rstest::rstest]
fn embedded_assets_with_a_frontend_is_rejected(
    #[values(AssetsOption::Clientside, AssetsOption::Inertia)] asset: AssetsOption,
) {
    let sel = wizard::Selections {
        db: DBOption::None,
        background: BackgroundOption::Async,
        asset,
    };
    // embedded requested with a frontend must be an error
    assert!(settings::Settings::from_wizard_checked(
        "x",
        &sel,
        OS::default(),
        /*embedded=*/ true
    )
    .is_err());
}

#[test]
fn embedded_assets_serverside_enables_feature() {
    let sel = wizard::Selections {
        db: DBOption::None,
        background: BackgroundOption::Async,
        asset: AssetsOption::Serverside,
    };
    let s = settings::Settings::from_wizard_checked("x", &sel, OS::default(), true)
        .expect("serverside+embedded is valid");
    assert!(s.features.names.contains(&"embedded-assets".to_string()));
}

// Regression: a fully flag-driven (non-interactive) `loco new ... --assets
// serverside` must NOT block on the embedded-assets Confirm prompt. With all
// core options supplied, `select_embedded_assets` honors the flag and never
// prompts. (Calling it here in a non-tty test would hang if it prompted.)
#[test]
fn embedded_assets_non_interactive_serverside_does_not_prompt() {
    let base = wizard::ArgsPlaceholder {
        db: Some(DBOption::None),
        bg: Some(BackgroundOption::Async),
        assets: Some(AssetsOption::Serverside),
        embedded_assets: false,
    };
    // no flag -> default false, no prompt
    assert!(
        !wizard::select_embedded_assets(&base, &AssetsOption::Serverside).unwrap(),
        "non-interactive serverside without --embedded-assets should be false"
    );
    // explicit --embedded-assets -> true, still no prompt
    let with_flag = wizard::ArgsPlaceholder {
        embedded_assets: true,
        ..base
    };
    assert!(
        wizard::select_embedded_assets(&with_flag, &AssetsOption::Serverside).unwrap(),
        "--embedded-assets should enable embedding without prompting"
    );
}

/// Ports for the boot tests. Serialized cases, but a killed run can leave a
/// socket in TIME_WAIT, so each boot takes a fresh one.
static NEXT_PORT: AtomicU16 = AtomicU16::new(5350);

/// Kills the spawned server however `run_boot` leaves — including by panic.
///
/// `duct` does not kill a child when its handle drops, and `run_boot`'s own
/// `kill()` sits after every assertion, so it is unreachable once any of them
/// fires: the startup deadline, the `/_health` check, or the harness killing
/// the whole run. The child then outlives the test still **holding its port**,
/// and because `NEXT_PORT` only counts up it is never reclaimed — the next run
/// on that machine binds against a stranger's listener and fails for a reason
/// unrelated to the code under test.
///
/// Not hypothetical: an aborted run left three servers behind, one of them 22
/// minutes old, and the next run's DB-less combos failed on `ConnectionRefused`
/// against a port a dead run still owned.
struct ServerGuard {
    handle: duct::Handle,
}

impl std::ops::Deref for ServerGuard {
    type Target = duct::Handle;

    fn deref(&self) -> &Self::Target {
        &self.handle
    }
}

impl Drop for ServerGuard {
    fn drop(&mut self) {
        // Both calls are no-ops if the happy path already killed and reaped it.
        //
        // `wait` is not redundant: `kill` only delivers the signal, so without
        // it the child lingers as a zombie holding its PID — which is exactly
        // what the test below caught.
        let _ = self.handle.kill();
        let _ = self.handle.wait();
    }
}

/// The guard's whole point is the path `run_boot` cannot reach, so it is tested
/// directly rather than through a combo: a bare `duct::Handle` survives its own
/// drop, and the guard must not.
///
/// Unix-only: it spawns `sleep` and polls liveness with `ps`, neither of which
/// exists on Windows — there the spawn dies immediately and the pre-drop
/// liveness assertion fails on a child that was never alive.
#[cfg(unix)]
#[test]
fn server_guard_kills_the_child_it_owns() {
    let guard = ServerGuard {
        handle: cmd!("sleep", "300")
            .stdout_capture()
            .stderr_capture()
            .unchecked()
            .start()
            .expect("spawn a long-running child"),
    };
    let pids = guard.pids();
    assert_eq!(pids.len(), 1, "one child to track");
    let pid = pids[0];
    assert!(
        process_is_alive(pid),
        "the child is running before the drop"
    );

    drop(guard);

    // `kill` is asynchronous: the signal is delivered, then the kernel reaps.
    let deadline = Instant::now() + Duration::from_secs(5);
    while process_is_alive(pid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        !process_is_alive(pid),
        "dropping the guard must kill the server; pid {pid} outlived it"
    );
}

#[cfg(unix)]
fn process_is_alive(pid: u32) -> bool {
    std::process::Command::new("ps")
        .args(["-p", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// One `GET` against a booted app: what the endpoint answered, and what it
/// answered *with*.
///
/// A hand-rolled request keeps the generator's test build free of an HTTP
/// client and TLS stack; "did this return 200 over loopback" needs neither.
/// The body comes back raw — callers only ever substring-match it, so response
/// framing (`content-length` or chunked) does not have to be interpreted.
fn http_get(port: u16, path: &str, accept: &str) -> std::io::Result<(u16, String)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAccept: {accept}\r\nConnection: close\r\n\r\n"
    )?;

    let mut response = Vec::new();
    stream.read_to_end(&mut response)?;
    let response = String::from_utf8_lossy(&response).into_owned();

    let status_line = response.lines().next().unwrap_or_default();
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| {
            std::io::Error::other(format!("no status code in response: {status_line:?}"))
        })?;

    let body = response
        .split_once("\r\n\r\n")
        .map_or(String::new(), |(_, body)| body.to_string());

    Ok((status, body))
}

fn http_status(port: u16, path: &str) -> std::io::Result<u16> {
    http_get(port, path, "*/*").map(|(status, _)| status)
}

/// One assertion about a booted app's HTTP surface: the request, the
/// status it must answer, and substrings its body must contain.
struct RouteCheck<'a> {
    path: &'a str,
    /// The `Accept` header: a browser asks for `text/html`.
    accept: &'a str,
    status: u16,
    body_contains: &'a [&'a str],
}

/// The variables a new app's `config/production.yaml` asks for, but for the
/// databases.
const PRODUCTION: &[(&str, &str)] = &[
    ("REDIS_URL", "redis://127.0.0.1"),
    ("JWT_SECRET", "Zk3v9QmT1xR7cW5pLb8nHs2yUd6fGj4a"),
    ("SESSION_SECRET", "Vq8dN2rXe5tYh7uJk1mCz9wBs4gLp6fA"),
    ("HOST", "https://example.com"),
    ("MAILER_HOST", "localhost"),
    ("MAILER_USER", "test"),
    ("MAILER_PASSWORD", "test"),
    ("SUPPORT_EMAIL", "support@example.com"),
];

/// A test of an app built with `embedded-assets`: every file of `assets/` is
/// found by its name, and the pages and mails need none on disk.
const EMBEDDED_TEST: &str = r#"use std::path::Path;

use loco_rs::{
    controller::{
        middleware::static_assets_embedded::get_embedded_static_assets,
        views::engine_embedded::get_embedded_templates,
    },
    testing::prelude::*,
};
use test_loco_template::app::App;

fn files(dir: &Path, prefix: &str, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{prefix}{}", path.file_name().unwrap().to_str().unwrap());
        if path.is_dir() {
            files(&path, &format!("{name}/"), found);
        } else {
            found.push(name);
        }
    }
}

#[tokio::test]
async fn nothing_of_assets_is_read_from_disk() -> Result<()> {
    let mut all = Vec::new();
    files(Path::new("assets"), "", &mut all);
    let templates = get_embedded_templates();
    let statics = get_embedded_static_assets();
    let mut mails = 0;
    for file in all {
        let Some(name) = file.strip_prefix("views/") else {
            assert!(statics.contains_key(&format!("/{file}")), "{file}");
            continue;
        };
        assert!(templates.contains_key(name), "{file}");
        if name.ends_with(".tera") {
            mails += 1;
        }
    }
    // The reset mail, the generated one, and the layout, each in two forms.
    assert_eq!(mails, 6);

    let app = boot_test::<App>().await?;
    let empty = std::env::temp_dir().join(format!("embedded-{}", std::process::id()));
    std::fs::create_dir_all(&empty)?;
    std::env::set_current_dir(&empty)?;
    let form = [("email", "ann@example.com")];
    app.request.post("/passwords").form(&form).await;
    app.assert_emails(1);
    let deliveries = app.ctx.mailer.deliveries();
    let mail = &deliveries.messages[0];
    assert!(mail.contains("this password reset page"), "{mail}");
    assert!(mail.contains("text/plain"), "{mail}");
    Ok(())
}
"#;

struct Tester {
    dir: PathBuf,
    env_map: HashMap<String, String>,
}

impl Tester {
    fn run_clippy(&self) -> Result<Output, std::io::Error> {
        // What the app's own CI and the agent skill ask for: no warning at all,
        // unknown lints of an older toolchain included.
        cmd!("cargo", "clippy", "--all-targets", "--", "-D", "warnings")
            .full_env(&self.env_map)
            .dir(&self.dir)
            .run()?;
        cmd!(
            "cargo",
            "clippy",
            // "--quiet",
            "--",
            "-W",
            "clippy::pedantic",
            "-W",
            "clippy::nursery",
            "-W",
            "rust-2018-idioms",
            "-A",
            "clippy::result_large_err"
        )
        .full_env(&self.env_map)
        // .stdout_null()
        // .stderr_null()
        .dir(&self.dir)
        .run()
    }

    fn run_skills_check(&self) -> Result<Output, std::io::Error> {
        cmd!("cargo", "loco", "skills", "--check")
            .full_env(&self.env_map)
            .dir(&self.dir)
            .run()
    }

    fn run_test(&self) -> Result<Output, std::io::Error> {
        cmd!("cargo", "test")
            // .stdout_null()
            // .stderr_null()
            .full_env(&self.env_map)
            .dir(&self.dir)
            .run()
    }

    /// Starts the app and proves it serves traffic.
    ///
    /// Everything else here asks whether the generated app *compiles*. Nothing
    /// asked whether it *runs*, which is how an app whose production config was
    /// a 0-byte file, and one pinned to a `loco-rs` that could not parse its own
    /// config, both passed a full green suite. Compiling is not the deliverable;
    /// a process that answers requests is.
    ///
    /// `/_ping` is liveness — the server is accepting connections. `/_health`
    /// additionally reaches the database, queue and cache the config names, so
    /// a 200 there means the config describes infrastructure that exists.
    /// Boots the app and asserts it answers. `routes` adds assertions beyond
    /// the built-in `/_ping`/`/_health` probes — used after the generators run,
    /// so that generated endpoints are not merely compiled but served.
    fn run_boot(&self, environment: &str, extra_env: &[(&str, &str)], routes: &[RouteCheck<'_>]) {
        self.run_boot_in(None, environment, extra_env, routes);
    }

    /// [`run_boot`](Self::run_boot), with the binary alone in the directory
    /// `alone`, when there is one.
    fn run_boot_in(
        &self,
        alone: Option<&std::path::Path>,
        environment: &str,
        extra_env: &[(&str, &str)],
        routes: &[RouteCheck<'_>],
    ) {
        let port = NEXT_PORT.fetch_add(1, Ordering::SeqCst);

        let mut env_map = self.env_map.clone();
        env_map.insert("LOCO_ENV".into(), environment.to_string());
        env_map.insert("PORT".into(), port.to_string());
        env_map.insert("BINDING".into(), "127.0.0.1".into());
        for (key, value) in extra_env {
            env_map.insert((*key).to_string(), (*value).to_string());
        }

        // Build to completion BEFORE the startup clock starts.
        //
        // `cargo loco start` compiles and only then serves, so timing it from
        // spawn measures the build, not the boot. That is not hypothetical: the
        // two serverside combos drew the first ports of a matrix run, paid the
        // coldest compile, and failed on `ConnectionRefused` at 90s while their
        // child was still in rustc — both passed alone against a warm target
        // (67s), and the embedded combo, which builds in-tree with no shared
        // target dir, needs 268s from cold. A deadline that a slow machine can
        // exhaust by compiling is a flake generator, and it reports the boot as
        // broken when the boot was never reached.
        cmd!("cargo", "build")
            .full_env(&env_map)
            .dir(&self.dir)
            .stdout_capture()
            .stderr_capture()
            .run()
            .unwrap_or_else(|e| panic!("could not build the {environment} server: {e}"));

        let start = if alone.is_some() {
            let built = super::shared_target().join("debug/test_loco_template-cli");
            cmd!(built, "start", "--no-banner")
        } else {
            cmd!("cargo", "loco", "start", "--no-banner")
        };
        let server = ServerGuard {
            handle: start
                .full_env(&env_map)
                .dir(alone.unwrap_or(&self.dir))
                .stdout_capture()
                .stderr_capture()
                .unchecked()
                .start()
                .unwrap_or_else(|e| panic!("could not spawn the {environment} server: {e}")),
        };

        // Poll rather than sleep a fixed amount: a cold start is dominated by
        // migrations, which vary. The binary is already built by here, so this
        // budget covers startup alone.
        let deadline = Instant::now() + Duration::from_secs(90);
        let mut last_error;
        let ping = loop {
            if let Some(output) = server
                .try_wait()
                .expect("could not poll the server process")
            {
                panic!(
                    "the {environment} server exited during startup with {}\n--- stdout ---\n{}\n\
                     --- stderr ---\n{}",
                    output.status,
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr),
                );
            }

            match http_status(port, "/_ping") {
                Ok(status) => break status,
                Err(e) => last_error = Some(e),
            }

            if Instant::now() >= deadline {
                // Report what the child was doing, not just that nobody
                // answered. `last_error` is always `ConnectionRefused` here —
                // it says a socket was closed, which is true of a server still
                // starting, one wedged on a migration, and one that never got
                // as far as binding. Only the child's own output separates
                // them, and without it this failure is undiagnosable from a CI
                // log: it took a re-run on a warm machine to learn that the
                // first occurrence was a compile that had not finished.
                let _ = server.kill();
                let logs = server.wait().ok().map_or_else(String::new, |output| {
                    format!(
                        "\n--- stdout ---\n{}\n--- stderr ---\n{}",
                        String::from_utf8_lossy(&output.stdout),
                        String::from_utf8_lossy(&output.stderr),
                    )
                });
                panic!(
                    "the {environment} server never answered on port {port} within 90s: \
                     {last_error:?}{logs}"
                );
            }
            std::thread::sleep(Duration::from_millis(500));
        };

        let health = http_status(port, "/_health");

        let route_results: Vec<_> = routes
            .iter()
            .map(|check| (check, http_get(port, check.path, check.accept)))
            .collect();

        let _ = server.kill();
        let output = server.wait().ok();

        let logs = output.map_or_else(String::new, |output| {
            format!(
                "\n--- stdout ---\n{}\n--- stderr ---\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            )
        });

        assert_eq!(ping, 200, "GET /_ping in {environment}{logs}");
        assert_eq!(
            health.expect("GET /_health"),
            200,
            "GET /_health in {environment}: the app is up but something it is configured to \
             use is not reachable{logs}"
        );

        for (check, result) in route_results {
            let (status, body) =
                result.unwrap_or_else(|e| panic!("GET {} in {environment}: {e}{logs}", check.path));
            assert_eq!(
                status, check.status,
                "GET {} in {environment} answered {status}, body: {body}{logs}",
                check.path
            );
            for needle in check.body_contains {
                assert!(
                    body.contains(needle),
                    "GET {} in {environment} should answer with {needle:?}, body: {body}{logs}",
                    check.path
                );
            }
        }
    }

    /// The app from an empty directory, with what the Dockerfile copies beside
    /// the binary.
    fn check_embedded(&self) {
        std::fs::write(self.dir.join("tests/embedded.rs"), EMBEDDED_TEST).unwrap();
        self.run_generate(&vec!["mailer", "post_mailer", "published"]);
        self.run_generate(&vec!["scaffold", "post", "title:string", "--no-auth"]);

        let image = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        for file in [
            "config/production.yaml",
            "assets/shared.ftl",
            "assets/i18n/en-US/main.ftl",
            "assets/i18n/de-DE/main.ftl",
        ] {
            let to = image.root.join(file);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(self.dir.join(file), to).unwrap();
        }
        // The requests below name no public host.
        let config = image.root.join("config/production.yaml");
        let yaml = std::fs::read_to_string(&config).unwrap();
        let any_host = yaml.replacen("\nserver:\n", "\nserver:\n  hosts: [\"*\"]\n", 1);
        assert_ne!(yaml, any_host);
        std::fs::write(&config, any_host).unwrap();
        let db_url = sqlite_url(&image.root.join("production.sqlite"));

        let page = |path, status, text| RouteCheck {
            path,
            accept: "text/html",
            status,
            body_contains: text,
        };
        self.run_boot_in(
            Some(&image.root),
            "production",
            &[&[("DATABASE_URL", &*db_url)], PRODUCTION].concat(),
            &[
                page("/", 200, &["<html"]),
                page("/session/new", 200, &["Sign in"]),
                page("/passwords/new", 200, &["<form"]),
                page("/posts", 200, &["<html"]),
                page("/posts/new", 200, &["<form"]),
                page("/nowhere", 404, &["The page you were looking for"]),
                page("/static/none.css", 404, &["not found :-("]),
            ],
        );
    }

    fn run_migrate(&self) -> Result<Output, std::io::Error> {
        cmd!("cargo", "loco", "db", "migrate")
            // .stdout_null()
            // .stderr_null()
            .full_env(&self.env_map)
            .dir(&self.dir)
            .run()
    }

    fn run_generate(&self, command: &Vec<&str>) {
        let base_command = vec!["loco", "generate"];

        // Concatenate base_command with the command vector
        let mut args = base_command.clone();
        args.extend(command);

        duct::cmd("cargo", &args)
            // .stdout_null()
            // .stderr_null()
            .full_env(&self.env_map)
            .dir(&self.dir)
            .run()
            .unwrap_or_else(|_| panic!("generate `{}`", command.join(" ")));

        self.run_clippy()
            .unwrap_or_else(|_| panic!("Run clippy after generate `{}`", command.join(" ")));

        self.run_test()
            .unwrap_or_else(|_| panic!("Run Test after generate `{}`", command.join(" ")));
    }

    fn run_generate_migration(&self, command: &Vec<&str>) {
        let base_command = vec!["loco", "generate", "migration"];

        // Concatenate base_command with the command vector
        let mut args = base_command.clone();
        args.extend(command);

        duct::cmd("cargo", &args)
            // .stdout_null()
            // .stderr_null()
            .full_env(&self.env_map)
            .dir(&self.dir)
            .run()
            .unwrap_or_else(|_| panic!("generate `{}`", command.join(" ")));

        self.run_migrate().unwrap_or_else(|_| {
            panic!(
                "Run migrate after creating the migration `{}`",
                command.join(" ")
            )
        });

        self.run_clippy().unwrap_or_else(|_| {
            panic!(
                "Run clippy after generate migration `{}`",
                command.join(" ")
            )
        });

        self.run_test().unwrap_or_else(|_| {
            panic!("Run Test after generate migration `{}`", command.join(" "))
        });
    }
}

/// A `sqlite://` URL for a file path. sea-orm checks connection strings with
/// the `url` crate, which rejects Windows backslashes (`C:\Users` reads as a
/// bad port), so the path uses forward slashes, which `SQLite` accepts on every
/// platform.
fn sqlite_url(path: &std::path::Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.display().to_string().replace('\\', "/")
    )
}
