//! Every combination `loco new` offers is an app that compiles, passes clippy
//! and its own tests, creates its databases and describes itself.
//!
//! The apps that build `loco-rs` with the same features share one Cargo
//! workspace, so each set of features compiles once and the apps compile side
//! by side. Apps with different features never meet: Cargo would add the
//! features up and hide one that is missing. Run with `--nocapture` to see each
//! step and the time it took.
//!
//! All of them take hours, so they are `#[ignore]`d and run every night
//! (`.github/workflows/loco-new-nightly.yml`), or with `-- --ignored`. A pull
//! request builds a sample with each database, queue and frontend in it.
//!
//! The apps with a `PostgreSQL` database or queue run their tests on the server
//! `LOCO_TEST_POSTGRES_URL` names. Without it they are only compiled and
//! linted.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use duct::cmd;
use loco::{
    generator::{executer::FileSystem, Generator},
    settings::Settings,
    wizard::{AssetsOption, BackgroundOption, DBOption, Selections},
    OS,
};

const ASSETS: [AssetsOption; 4] = [
    AssetsOption::Serverside,
    AssetsOption::Clientside,
    AssetsOption::Inertia,
    AssetsOption::None,
];

struct App {
    name: String,
    settings: Settings,
    /// Uses `PostgreSQL` for its data or its queue.
    postgres: bool,
    /// Uses `Redis` for its queue.
    redis: bool,
}

impl App {
    fn new(
        db: &DBOption,
        background: &BackgroundOption,
        asset: &AssetsOption,
        embedded: bool,
    ) -> Self {
        let name = format!(
            "{db:?}-{background:?}-{asset:?}{}",
            if embedded { "-embedded" } else { "" }
        )
        .to_lowercase();
        let selections = Selections {
            db: db.clone(),
            background: background.clone(),
            asset: asset.clone(),
        };
        let mut settings =
            Settings::from_wizard_checked(&name, &selections, OS::default(), embedded).unwrap();
        settings.loco_version_text = format!(
            r#"version="*", path="{}""#,
            concat!(env!("CARGO_MANIFEST_DIR"), "/..").replace('\\', "/")
        );
        settings.kamal = true;
        Self {
            name,
            settings,
            postgres: *db == DBOption::Postgres || *background == BackgroundOption::QueuePostgres,
            redis: *background == BackgroundOption::QueueRedis,
        }
    }

    fn features(&self) -> Vec<String> {
        let mut features = self.settings.features.names.clone();
        features.sort();
        features
    }

    /// Compiled with a database driver, for its data or its queue.
    fn has_sql(&self) -> bool {
        self.features()
            .iter()
            .any(|f| f == "sqlite" || f == "postgres")
    }

    /// Uses `PostgreSQL` for its queue alone.
    fn queue_only(&self) -> bool {
        self.postgres
            && self
                .settings
                .db
                .as_ref()
                .is_none_or(|db| db.kind != DBOption::Postgres)
    }

    fn generate(&self, dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        let files = FileSystem::new(Path::new("base_template"), dir);
        Generator::new(Arc::new(files), self.settings.clone())
            .run()
            .unwrap_or_else(|e| panic!("generate {}: {e}", self.name));
    }

    fn binary(&self, target: &Path) -> PathBuf {
        target.join("debug").join(format!(
            "{}-cli{}",
            self.settings.module_name,
            std::env::consts::EXE_SUFFIX
        ))
    }
}

/// Writes the manifest of a workspace of the apps in `root`. Cargo reads the
/// profiles and `workspace.dependencies` only there, so they move up from the
/// apps, whose features and database driver are the same.
fn make_workspace(root: &Path, apps: &[App]) {
    let mut workspace = toml::Table::new();
    for app in apps {
        let path = root.join(&app.name).join("Cargo.toml");
        let mut manifest: toml::Table = std::fs::read_to_string(&path).unwrap().parse().unwrap();
        let mut own = manifest.remove("workspace").unwrap();
        let own = own.as_table_mut().unwrap();
        own.insert("resolver".into(), "2".into());
        own.insert(
            "members".into(),
            apps.iter()
                .map(|app| app.name.clone())
                .collect::<Vec<_>>()
                .into(),
        );
        workspace.insert("workspace".into(), own.clone().into());
        workspace.insert("profile".into(), manifest.remove("profile").unwrap());
        std::fs::write(path, manifest.to_string()).unwrap();
    }
    std::fs::write(root.join("Cargo.toml"), workspace.to_string()).unwrap();
}

fn cargo(dir: &Path, target: &Path, args: &[&str]) -> duct::Expression {
    cmd("cargo", args)
        .dir(dir)
        .env("CARGO_TARGET_DIR", target)
        .env("CARGO_INCREMENTAL", "0")
        // Nobody debugs these, and they build faster without.
        .env("CARGO_PROFILE_DEV_DEBUG", "0")
        .env("RUSTFLAGS", "-D warnings")
        // An app has the default.
        .env_remove("RUST_MIN_STACK")
}

/// The database on the test server for an app that uses one. Its name fits in
/// the 63 bytes `PostgreSQL` keeps.
fn postgres_url(app: &App, environment: &str) -> Option<String> {
    let name = app.settings.module_name.replace("queuepostgres", "qpg");
    app.postgres
        .then(postgres_server)
        .flatten()
        .map(|server| format!("{server}/{name}_{environment}"))
}

/// The variables that name an app's databases, on the test server.
fn databases(expression: duct::Expression, app: &App, environment: &str) -> duct::Expression {
    let expression = expression.env("LOCO_ENV", environment);
    match postgres_url(app, environment) {
        Some(url) if app.queue_only() => expression.env("QUEUE_URL", url),
        Some(url) => expression.env("DATABASE_URL", url),
        None => expression,
    }
}

fn postgres_server() -> Option<String> {
    std::env::var("LOCO_TEST_POSTGRES_URL")
        .ok()
        .map(|url| url.trim_end_matches('/').to_string())
}

/// The test binaries among cargo's messages, with the directory of the package.
fn test_binaries(messages: &str) -> Vec<(PathBuf, PathBuf)> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["profile"]["test"] == true)
        .filter_map(|message| {
            let manifest = Path::new(message["manifest_path"].as_str()?);
            let binary = message["executable"].as_str()?;
            Some((manifest.parent()?.to_path_buf(), PathBuf::from(binary)))
        })
        .collect()
}

/// The output of `expression`, or what went wrong. How long it took goes to
/// stderr, for `--nocapture`.
fn run(what: &str, expression: &duct::Expression) -> Result<String, String> {
    let started = std::time::Instant::now();
    let output = expression
        .stderr_to_stdout()
        .stdout_capture()
        .unchecked()
        .run()
        .unwrap_or_else(|e| panic!("{what}: {e}"));
    eprintln!("{what}: {} ({:.0?})", output.status, started.elapsed());
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        return Ok(text);
    }
    Err(format!("== {what}: {}\n{text}", output.status))
}

/// Apps with the same features, generated into one workspace. An app alone is
/// built in its own directory, as `loco new` leaves it.
struct Workspace {
    apps: Vec<App>,
    tree: tree_fs::Tree,
    root: PathBuf,
    target: PathBuf,
    /// Every test binary, with the directory of its app.
    tests: Vec<(PathBuf, PathBuf)>,
    failures: Vec<String>,
}

impl Workspace {
    fn generate(apps: Vec<App>) -> Self {
        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        for app in &apps {
            app.generate(&tree.root.join(&app.name));
        }
        let root = if let [app] = &apps[..] {
            tree.root.join(&app.name)
        } else {
            make_workspace(&tree.root, &apps);
            tree.root.clone()
        };
        Self {
            apps,
            tree,
            root,
            target: super::shared_target(),
            tests: vec![],
            failures: vec![],
        }
    }

    fn dir(&self, app: &App) -> PathBuf {
        self.tree.root.join(&app.name)
    }

    fn binary(&self, app: &App, args: &[&str], environment: &str) -> duct::Expression {
        let expression = cmd(app.binary(&self.target), args).dir(self.dir(app));
        databases(expression, app, environment)
    }

    /// Records a failure. `true` when `expression` succeeded.
    fn step(&mut self, what: &str, expression: &duct::Expression) -> bool {
        match run(what, expression) {
            Ok(_) => true,
            Err(failure) => {
                self.failures.push(failure);
                false
            }
        }
    }

    fn clippy(&mut self) -> bool {
        let clippy = cargo(
            &self.root,
            &self.target,
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--keep-going",
                "--",
                "-D",
                "warnings",
            ],
        );
        let what = format!("clippy [{}]", self.apps[0].features().join(","));
        self.step(&what, &clippy)
    }

    /// The apps as they are deployed, without what only their tests turn on.
    fn compile(&mut self) -> bool {
        let check = cargo(
            &self.root,
            &self.target,
            &["check", "--workspace", "--keep-going"],
        );
        let what = format!("check [{}]", self.apps[0].features().join(","));
        self.step(&what, &check)
    }

    /// The tests, and with them the binaries.
    fn build(&mut self) -> bool {
        let build = cargo(
            &self.root,
            &self.target,
            &[
                "test",
                "--workspace",
                "--no-run",
                "--message-format",
                "json-render-diagnostics",
            ],
        );
        let what = format!("build [{}]", self.apps[0].features().join(","));
        match run(&what, &build) {
            Ok(messages) => {
                self.tests = test_binaries(&messages);
                // `doctor` reads it beside the app's Cargo.toml.
                let lock = self.root.join("Cargo.lock");
                for app in self.apps.iter().filter(|_| self.apps.len() > 1) {
                    std::fs::copy(&lock, self.dir(app).join("Cargo.lock")).unwrap();
                }
                true
            }
            Err(failure) => {
                self.failures.push(failure);
                false
            }
        }
    }

    /// What a new app does first, on a server without its databases, and its
    /// own tests.
    fn check_apps(&mut self) {
        for index in 0..self.apps.len() {
            let app = &self.apps[index];
            let name = app.name.clone();
            if app.postgres && postgres_server().is_none() {
                eprintln!("{name}: tests skipped, LOCO_TEST_POSTGRES_URL is not set");
                continue;
            }
            let mut steps = vec![];
            if app.has_sql() {
                self.drop_databases(app);
                // Twice: a container runs it at every start.
                for step in ["db prepare", "db prepare again"] {
                    let prepare = self.binary(app, &["db", "prepare"], "development");
                    steps.push((step, prepare));
                }
            }
            steps.push((
                "skills --check",
                self.binary(app, &["skills", "--check"], "development"),
            ));
            // It connects to the database and to the queue.
            if !app.redis || cfg!(unix) {
                steps.push(("doctor", self.binary(app, &["doctor"], "development")));
            }
            steps.extend(self.tests(app));
            for (step, expression) in steps {
                self.step(&format!("{name}: {step}"), &expression);
            }
            let app = &self.apps[index];
            if app.has_sql() {
                self.drop_databases(app);
            }
        }
    }

    /// Migrates, tests, and builds the frontend with the types the tests wrote.
    fn check_scaffolds(&mut self) {
        for index in 0..self.apps.len() {
            let app = &self.apps[index];
            let name = app.name.clone();
            let mut steps = vec![(
                "db prepare",
                self.binary(app, &["db", "prepare"], "development"),
            )];
            steps.extend(self.tests(app));
            let frontend = self.dir(app).join("frontend");
            if frontend.is_dir() {
                // Git ignores it, so a fresh clone runs its tests without it.
                let dist = frontend.join("dist");
                if dist.is_dir() {
                    std::fs::remove_dir_all(dist).expect("removes the placeholder");
                }
                let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
                steps.push(("npm install", cmd!(npm, "install").dir(&frontend)));
                steps.push(("npm run build", cmd!(npm, "run", "build").dir(&frontend)));
            }
            for (step, expression) in steps {
                self.step(&format!("{name}: {step}"), &expression);
            }
        }
    }

    /// Runs what [`Self::build`] compiled, the way `cargo test` does. `cargo
    /// test -p` would compile `loco-rs` again for each app.
    fn tests(&self, app: &App) -> Vec<(&'static str, duct::Expression)> {
        let dir = self.dir(app).canonicalize().unwrap();
        let tests: Vec<_> = self
            .tests
            .iter()
            .filter(|(of, _)| of.canonicalize().unwrap() == dir)
            .map(|(_, binary)| {
                let test = cmd!(binary)
                    .dir(&dir)
                    .env("CARGO_MANIFEST_DIR", &dir)
                    .env_remove("RUST_MIN_STACK");
                ("test", databases(test, app, "test"))
            })
            .collect();
        assert!(!tests.is_empty(), "{} has no tests", app.name);
        tests
    }

    /// There is nothing to drop for an app that did not get that far.
    fn drop_databases(&self, app: &App) {
        if app.postgres {
            for environment in ["development", "test"] {
                let _ = run("db drop", &self.binary(app, &["db", "drop"], environment));
            }
        }
    }

    /// Removes the apps' own artifacts, some 100 MB for each.
    fn finish(self) -> Vec<String> {
        let packages: Vec<_> = self.apps.iter().flat_map(|app| ["-p", &app.name]).collect();
        let clean = cargo(
            &self.root,
            &self.target,
            &[&["clean"][..], &packages].concat(),
        );
        let _ = run("clean", &clean);
        self.failures
    }
}

/// The apps with this database and queue, grouped by the features they have.
/// A target directory already holds the dependencies of a group that ran
/// before, whichever test it ran in.
fn groups(db: &DBOption, background: &BackgroundOption) -> Vec<Vec<App>> {
    let mut groups: BTreeMap<Vec<String>, Vec<App>> = BTreeMap::new();
    for asset in &ASSETS {
        for embedded in [false, true] {
            if embedded && *asset != AssetsOption::Serverside {
                continue;
            }
            let app = App::new(db, background, asset, embedded);
            groups.entry(app.features()).or_default().push(app);
        }
    }
    groups.into_values().collect()
}

/// The databases, queues and frontends `loco new` offers, each at least once.
#[rstest::rstest]
#[case(DBOption::Sqlite, BackgroundOption::QueueRedis, AssetsOption::Inertia)]
#[case(DBOption::Sqlite, BackgroundOption::Blocking, AssetsOption::Serverside)]
#[case(
    DBOption::Postgres,
    BackgroundOption::QueuePostgres,
    AssetsOption::Clientside
)]
#[case(DBOption::None, BackgroundOption::QueueSqlite, AssetsOption::None)]
#[case(DBOption::None, BackgroundOption::Async, AssetsOption::Serverside)]
#[serial_test::serial]
fn a_sample_compiles_and_passes_its_tests(
    #[case] db: DBOption,
    #[case] background: BackgroundOption,
    #[case] asset: AssetsOption,
) {
    let _serialized = super::one_at_a_time();
    check(vec![vec![App::new(&db, &background, &asset, false)]]);
}

#[rstest::rstest]
#[ignore = "takes hours; runs every night"]
#[serial_test::serial]
fn every_combination_compiles_and_passes_its_tests(
    #[values(DBOption::Sqlite, DBOption::Postgres, DBOption::None)] db: DBOption,
    #[values(
        BackgroundOption::Async,
        BackgroundOption::QueueRedis,
        BackgroundOption::QueuePostgres,
        BackgroundOption::QueueSqlite,
        BackgroundOption::Blocking
    )]
    background: BackgroundOption,
) {
    let _serialized = super::one_at_a_time();
    check(groups(&db, &background));
}

/// Compiles, lints, tests and runs each group of apps.
fn check(groups: Vec<Vec<App>>) {
    let mut failures = Vec::new();
    for apps in groups {
        let mut workspace = Workspace::generate(apps);
        // The embedded app differs in one feature of `loco-rs`: its build shows
        // what the code is worth, and compiling `loco-rs` twice more does not.
        if !workspace.apps[0]
            .features()
            .contains(&"embedded-assets".to_string())
        {
            workspace.compile();
            workspace.clippy();
        }
        if workspace.build() {
            workspace.check_apps();
        }
        failures.extend(workspace.finish());
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// `generate scaffold` in an app with each kind of frontend: the code passes
/// clippy, its tests and, with a `frontend/`, the type check and the build.
#[test]
#[serial_test::serial]
fn a_scaffold_builds_on_every_frontend() {
    check_generated(true, &[&SCAFFOLD]);
}

/// The same in an app that adds the sign-in itself: a new app with a database
/// has it, so these leave it out first.
#[test]
#[ignore = "runs every night"]
#[serial_test::serial]
fn a_sign_in_added_later_builds_on_every_frontend() {
    check_generated(false, &[&["generate", "authentication"], &SCAFFOLD]);
}

const SCAFFOLD: [&str; 9] = [
    "generate",
    "scaffold",
    "post",
    "title:string!",
    "content:text!",
    "published:bool!",
    "views:int!",
    "summary:text",
    "rating:int",
];

/// Does what `generate authentication` asks for, as it closes every route: the
/// pages the app has stay public.
fn open_every_route(app: &Path) {
    let path = app.join("src/routes.rs");
    let routes = std::fs::read_to_string(&path).unwrap();
    let (start, body) = routes.split_once("RouteSet) {").unwrap();
    let body = body.trim_end().strip_suffix('}').unwrap();
    let routes = format!(
        "{start}RouteSet) {{\n    routes.allow_unauthenticated(|routes| {{{body}    }});\n}}\n"
    );
    std::fs::write(path, routes).unwrap();
}

/// Runs `generators` in an app with each kind of frontend, new `with_sign_in`
/// or without.
fn check_generated(with_sign_in: bool, generators: &[&[&str]]) {
    let _serialized = super::one_at_a_time();

    let apps = ASSETS
        .iter()
        .map(|asset| {
            let mut app = App::new(&DBOption::Sqlite, &BackgroundOption::Async, asset, false);
            app.settings.auth = with_sign_in;
            app
        })
        .collect();
    let mut workspace = Workspace::generate(apps);
    if !with_sign_in {
        for app in &workspace.apps {
            open_every_route(&workspace.dir(app));
        }
    }
    if workspace.build() {
        for index in 0..workspace.apps.len() {
            for args in generators {
                let app = &workspace.apps[index];
                let what = format!("{}: {}", app.name, args[..2].join(" "));
                let generate = workspace.binary(app, args, "development");
                workspace.step(&what, &generate);
            }
        }
        workspace.clippy();
        if workspace.build() {
            workspace.check_scaffolds();
        }
    }
    let failures = workspace.finish();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
