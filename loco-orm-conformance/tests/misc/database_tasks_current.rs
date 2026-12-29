//! `tasks/database_tasks_test.rb`, the `create_current` / `drop_current` rows (unit XE, D2400). Rails stubs
//! `DatabaseTasks.create` and asserts it was called with each configuration of the environments a task covers;
//! here the databases are SQLite files in a scratch directory, and the assertion is which configurations the task
//! reports, in order, and which files exist afterwards (Rails' `development` task covers `test` too, unless
//! `SKIP_TEST_DATABASE`).
use loco_orm::migrate::{
    AdapterTask, CreateReport, DatabaseTasks, DbConfig, EnvConfigs, TaskFuture,
};
use loco_orm::Db;
use loco_orm_conformance::oracle::{known_gap, rails_skipped, unchecked, use_class, Dialect};
use loco_orm_conformance::prelude::*;
use std::path::PathBuf;

const ENVS: [&str; 3] = ["development", "test", "production"];

struct World {
    configs: EnvConfigs,
    /// `(environment, file)` of every database.
    files: Vec<(&'static str, PathBuf)>,
}

fn world(tag: &str, three_tier: bool) -> World {
    let root = std::env::temp_dir().join(format!("xe_dbtasks_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let names: &[&str] = if three_tier {
        &["primary", "secondary"]
    } else {
        &["primary"]
    };
    let mut configs = EnvConfigs::new();
    let mut files = Vec::new();
    for env in ENVS {
        let mut dbs = Vec::new();
        for name in names {
            let file = root.join(format!("{env}-{name}.sqlite3"));
            // Rails' `config_for(env, name)`: the report names both.
            dbs.push(DbConfig::named(
                &format!("{env}/{name}"),
                &format!("sqlite://{}", file.display()),
            ));
            files.push((env, file));
        }
        configs = configs.env(env, dbs);
    }
    World { configs, files }
}

/// The names of every configuration of `envs`, in Rails' order: by environment, then as configured.
fn configs_of(w: &World, envs: &[&str]) -> Vec<String> {
    envs.iter()
        .flat_map(|env| w.configs.for_env(env, None))
        .map(|c| c.name.clone())
        .collect()
}

/// `assert_called_for_configs(:create | :drop, [..])`: the task ran for each configuration of `envs`, in order,
/// and warned about none.
fn ran_for(w: &World, report: &CreateReport, envs: &[&str]) -> bool {
    report.done == configs_of(w, envs) && report.warnings.is_empty()
}

/// `configs.connect(env)` opens the first database of `env`: a table made through it is in that file and no other.
async fn connects_to(w: &World, env: &str) -> bool {
    let db = w.configs.connect(env).await.unwrap();
    loco_orm::raw::execute("CREATE TABLE mark (id INTEGER PRIMARY KEY)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
    let marked = |file: &PathBuf| {
        let bytes = std::fs::read(file).unwrap();
        bytes.windows(17).any(|part| part == b"CREATE TABLE mark")
    };
    let there = w.files.iter().filter(|(_, file)| file.exists());
    let found: Vec<_> = there.filter(|(_, file)| marked(file)).collect();
    let first = w.files.iter().find(|(of, _)| *of == env);
    found.len() == 1 && first == found.first().copied()
}

/// Rails' `production`: one or two databases on remote hosts. `.invalid` never resolves.
fn remote(names: &[&str]) -> EnvConfigs {
    let dbs = names
        .iter()
        .map(|n| DbConfig::named(n, &format!("postgres://{n}-db-host.invalid/{n}-db")))
        .collect();
    EnvConfigs::new().env("production", dbs)
}

/// Whether the task tried the remote databases: it asked the host, or ran for each of `names`.
fn tried_remote(result: &loco_orm::Result<CreateReport>, names: &[&str]) -> bool {
    result.as_ref().map_or_else(
        |e| e.to_string().contains(names[0]),
        |report| report.done == names,
    )
}

fn existing(w: &World, envs: &[&str]) -> bool {
    w.files
        .iter()
        .all(|(env, file)| file.exists() == envs.contains(env))
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_current_environment_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("est_creates_current_environment_database", false);
    let report = DatabaseTasks::create_current(&w.configs, "test", false)
        .await
        .unwrap();
    check_held(
        "L582",
        &["assert"],
        ran_for(&w, &report, &["test"]) && existing(&w, &["test"]),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_current_environment_database_with_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails looks at no host here: only `create_all` leaves a remote database alone.
    let names = &["primary"];
    let r = DatabaseTasks::create_current(&remote(names), "production", false).await;
    check_held("L596", &["assert"], tried_remote(&r, names));
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_test_and_development_databases_when_env_was_not_specified(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("ent_databases_when_env_was_not_specified", false);
    let report = DatabaseTasks::create_current(&w.configs, "development", false)
        .await
        .unwrap();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["development", "test"]) && existing(&w, &["development", "test"]),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_test_and_development_databases_when_rails_env_is_development(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("_databases_when_rails_env_is_development", false);
    let report = DatabaseTasks::create_current(&w.configs, "development", false)
        .await
        .unwrap();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["development", "test"]) && existing(&w, &["development", "test"]),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_development_database_without_test_database_when_skip_test_database(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("ut_test_database_when_skip_test_database", false);
    let report = DatabaseTasks::create_current(&w.configs, "development", true)
        .await
        .unwrap();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["development"]) && existing(&w, &["development"]),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_establishes_connection_for_the_given_environments() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("es_connection_for_the_given_environments", false);
    DatabaseTasks::create_current(&w.configs, "development", false)
        .await
        .unwrap();
    // Rails connects the process to `development` at the end. There is no such connection here: the caller opens it.
    assert!(connects_to(&w, "development").await);
    let _ = known_gap(Dialect::current(), "task-connects-process");
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_current_environment_database_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("t_creates_current_environment_database_2", true);
    let report = DatabaseTasks::create_current(&w.configs, "test", false)
        .await
        .unwrap();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["test"]) && existing(&w, &["test"]),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_current_environment_database_with_url_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails looks at no host here: only `create_all` leaves a remote database alone.
    let names = &["primary", "secondary"];
    let r = DatabaseTasks::create_current(&remote(names), "production", false).await;
    let tried = tried_remote(&r, names);
    // The first host answers nothing, which ends the task: two files show that it goes on to the secondary.
    let w = world("create_both", true);
    let report = DatabaseTasks::create_current(&w.configs, "production", false)
        .await
        .unwrap();
    let left: &[&str] = &["production"];
    let both = ran_for(&w, &report, &["production"]) && existing(&w, left);
    check_held("L49", &["assert"], tried && both);
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_test_and_development_databases_when_env_was_not_specified_2(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("t_databases_when_env_was_not_specified_2", true);
    let report = DatabaseTasks::create_current(&w.configs, "development", false)
        .await
        .unwrap();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["development", "test"]) && existing(&w, &["development", "test"]),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_test_and_development_databases_when_rails_env_is_development_2(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("atabases_when_rails_env_is_development_2", true);
    let report = DatabaseTasks::create_current(&w.configs, "development", false)
        .await
        .unwrap();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["development", "test"]) && existing(&w, &["development", "test"]),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_establishes_connection_for_the_given_environments_config() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("ection_for_the_given_environments_config", true);
    DatabaseTasks::create_current(&w.configs, "development", false)
        .await
        .unwrap();
    // Rails connects the process to `development` at the end. There is no such connection here: the caller opens it.
    assert!(connects_to(&w, "development").await);
    let _ = known_gap(Dialect::current(), "task-connects-process");
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_current_environment_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("_test_drops_current_environment_database", false);
    // Every database exists first; the task removes those of the current environments.
    DatabaseTasks::create_all(
        &w.configs
            .for_env("development", None)
            .into_iter()
            .chain(w.configs.for_env("test", None))
            .chain(w.configs.for_env("production", None))
            .cloned()
            .collect::<Vec<_>>(),
    )
    .await
    .unwrap();
    let report = DatabaseTasks::drop_current(&w.configs, "test", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["test"].contains(e))
        .collect();
    check_held(
        "L888",
        &["assert"],
        ran_for(&w, &report, &["test"]) && existing(&w, &remaining),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_current_environment_database_with_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails looks at no host here: only `drop_all` leaves a remote database alone.
    let names = &["primary"];
    let r = DatabaseTasks::drop_current(&remote(names), "production", false).await;
    check_held("L902", &["assert"], tried_remote(&r, names));
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_test_and_development_databases_when_env_was_not_specified(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("ent_databases_when_env_was_not_specified", false);
    // Every database exists first; the task removes those of the current environments.
    DatabaseTasks::create_all(
        &w.configs
            .for_env("development", None)
            .into_iter()
            .chain(w.configs.for_env("test", None))
            .chain(w.configs.for_env("production", None))
            .cloned()
            .collect::<Vec<_>>(),
    )
    .await
    .unwrap();
    let report = DatabaseTasks::drop_current(&w.configs, "development", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["development", "test"].contains(e))
        .collect();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["development", "test"]) && existing(&w, &remaining),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_testand_development_databases_when_rails_env_is_development(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("_databases_when_rails_env_is_development", false);
    // Every database exists first; the task removes those of the current environments.
    DatabaseTasks::create_all(
        &w.configs
            .for_env("development", None)
            .into_iter()
            .chain(w.configs.for_env("test", None))
            .chain(w.configs.for_env("production", None))
            .cloned()
            .collect::<Vec<_>>(),
    )
    .await
    .unwrap();
    let report = DatabaseTasks::drop_current(&w.configs, "development", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["development", "test"].contains(e))
        .collect();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["development", "test"]) && existing(&w, &remaining),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_current_environment_database_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("est_drops_current_environment_database_2", true);
    // Every database exists first; the task removes those of the current environments.
    DatabaseTasks::create_all(
        &w.configs
            .for_env("development", None)
            .into_iter()
            .chain(w.configs.for_env("test", None))
            .chain(w.configs.for_env("production", None))
            .cloned()
            .collect::<Vec<_>>(),
    )
    .await
    .unwrap();
    let report = DatabaseTasks::drop_current(&w.configs, "test", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["test"].contains(e))
        .collect();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["test"]) && existing(&w, &remaining),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_current_environment_database_with_url_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails looks at no host here: only `drop_all` leaves a remote database alone.
    let names = &["primary", "secondary"];
    let r = DatabaseTasks::drop_current(&remote(names), "production", false).await;
    let tried = tried_remote(&r, names);
    // The first host answers nothing, which ends the task: two files show that it goes on to the secondary.
    let w = world("drop_both", true);
    DatabaseTasks::create_current(&w.configs, "production", false)
        .await
        .unwrap();
    let report = DatabaseTasks::drop_current(&w.configs, "production", false)
        .await
        .unwrap();
    let left: &[&str] = &[];
    let both = ran_for(&w, &report, &["production"]) && existing(&w, left);
    check_held("L49", &["assert"], tried && both);
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_test_and_development_databases_when_env_was_not_specified_2(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("t_databases_when_env_was_not_specified_2", true);
    // Every database exists first; the task removes those of the current environments.
    DatabaseTasks::create_all(
        &w.configs
            .for_env("development", None)
            .into_iter()
            .chain(w.configs.for_env("test", None))
            .chain(w.configs.for_env("production", None))
            .cloned()
            .collect::<Vec<_>>(),
    )
    .await
    .unwrap();
    let report = DatabaseTasks::drop_current(&w.configs, "development", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["development", "test"].contains(e))
        .collect();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["development", "test"]) && existing(&w, &remaining),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_testand_development_databases_when_rails_env_is_development_2(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("atabases_when_rails_env_is_development_2", true);
    // Every database exists first; the task removes those of the current environments.
    DatabaseTasks::create_all(
        &w.configs
            .for_env("development", None)
            .into_iter()
            .chain(w.configs.for_env("test", None))
            .chain(w.configs.for_env("production", None))
            .cloned()
            .collect::<Vec<_>>(),
    )
    .await
    .unwrap();
    let report = DatabaseTasks::drop_current(&w.configs, "development", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["development", "test"].contains(e))
        .collect();
    check_held(
        "L49",
        &["assert"],
        ran_for(&w, &report, &["development", "test"]) && existing(&w, &remaining),
    );
}

// ---- purge, truncate, charset, collation, schema file ------------------------------------------

const JUNK: &[u8] = b"junk";

fn make_sqlite(file: &std::path::Path) {
    std::fs::write(file, JUNK).unwrap();
}

/// The junk is gone and an empty database is in its place.
async fn made_again(file: &std::path::Path) -> bool {
    let db = Db::connect(&format!("sqlite://{}", file.display())).await;
    let Ok(db) = db else {
        return false;
    };
    let tables = db.schema().tables().await;
    db.close().await;
    tables.is_ok_and(|names| names.is_empty())
}

#[tokio::test]
async fn tasks__database_tasks__test_purges_current_environment_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("purges_current", false);
    for (_, file) in &w.files {
        make_sqlite(file);
    }
    DatabaseTasks::purge_current(&w.configs, "production", true)
        .await
        .unwrap();
    // Only the current environment's database is dropped and made again (empty).
    let untouched = |env: &str| {
        w.files
            .iter()
            .filter(|(e, _)| *e == env)
            .all(|(_, f)| std::fs::read(f).is_ok_and(|held| held == JUNK))
    };
    let (_, prod) = w.files.iter().find(|(e, _)| *e == "production").unwrap();
    check_held(
        "L1285",
        &["assert"],
        made_again(prod).await && untouched("development") && untouched("test"),
    );
    // Rails connects the process to `production` at the end; here the caller does.
    check_held("L1290", &["assert"], connects_to(&w, "production").await);
}

#[tokio::test]
async fn tasks__database_tasks__test_purge_all_local_configurations() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("purge_all", false);
    for (_, file) in &w.files {
        make_sqlite(file);
    }
    let all: Vec<&DbConfig> = w.configs.for_env("development", None);
    DatabaseTasks::purge_all(&all).await.unwrap();
    let dev = w.files.iter().find(|(e, _)| *e == "development").unwrap();
    check_held("L1305", &["assert"], made_again(&dev.1).await);
}

async fn truncated(tag: &str, env: &str, expect: &[&str]) -> bool {
    let w = world(tag, true);
    for (_, file) in &w.files {
        let db = Db::connect(&format!("sqlite://{}", file.display()))
            .await
            .unwrap();
        loco_orm::raw::execute("CREATE TABLE t (id INTEGER PRIMARY KEY)")
            .run()
            .on(&db)
            .await
            .unwrap();
        loco_orm::raw::execute("INSERT INTO t DEFAULT VALUES")
            .run()
            .on(&db)
            .await
            .unwrap();
        db.close().await;
    }
    let emptied = DatabaseTasks::truncate_current(&w.configs, env)
        .await
        .unwrap();
    // `truncate_tables` was called for each configuration of the environment, in order.
    let each: Vec<String> = emptied.iter().map(|(name, _)| name.clone()).collect();
    let mut ok =
        each == configs_of(&w, expect) && emptied.iter().all(|(_, tables)| tables == &["t"]);
    for (e, file) in &w.files {
        let db = Db::connect(&format!("sqlite://{}", file.display()))
            .await
            .unwrap();
        let (n,): (i64,) = loco_orm::raw::query("SELECT count(*) FROM t")
            .one()
            .on(&db)
            .await
            .unwrap();
        db.close().await;
        ok &= (n == 0) == expect.contains(e);
    }
    ok
}

#[tokio::test]
async fn tasks__database_tasks__test_truncate_all_databases_for_environment() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check_held(
        "L49",
        &["assert"],
        truncated("trunc_env", "test", &["test"]).await,
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_truncate_all_databases_with_url_for_environment() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check_held(
        "L49",
        &["assert"],
        truncated("trunc_url", "production", &["production"]).await,
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_truncate_all_development_databases_when_env_is_not_specified()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check_held(
        "L49",
        &["assert"],
        truncated("trunc_dev", "development", &["development"]).await,
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_truncate_all_development_databases_when_env_is_development() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check_held(
        "L49",
        &["assert"],
        truncated("trunc_dev2", "development", &["development"]).await,
    );
}

/// The adapter's task: each question it gets, with the configuration it is about.
#[derive(Clone, Debug, Default)]
struct Asked(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl Asked {
    fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
    fn note(&self, question: &str, config: &DbConfig) {
        self.0
            .lock()
            .unwrap()
            .push(format!("{question}({})", config.name));
    }
}

impl AdapterTask for Asked {
    fn charset<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, String> {
        self.note("charset", config);
        Box::pin(async { Ok("UTF-8".to_owned()) })
    }
    fn collation<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, Option<String>> {
        self.note("collation", config);
        Box::pin(async { Ok(None) })
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_charset_current() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("charset_current", false);
    let asked = Asked::default();
    DatabaseTasks::new("db")
        .register_task("sqlite", std::sync::Arc::new(asked.clone()))
        .charset_current(&w.configs, "production", Some("production/primary"))
        .await
        .unwrap();
    check_held(
        "L1498",
        &["assert"],
        asked.calls() == ["charset(production/primary)"],
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_collation_current() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("collation_current", false);
    let asked = Asked::default();
    DatabaseTasks::new("db")
        .register_task("sqlite", std::sync::Arc::new(asked.clone()))
        .collation_current(&w.configs, "production", Some("production/primary"))
        .await
        .unwrap();
    check_held(
        "L1531",
        &["assert"],
        asked.calls() == ["collation(production/primary)"],
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_check_schema_file() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let out = DatabaseTasks::check_schema_file(std::path::Path::new("awesome-file.sql"));
    check_held(
        "L1688",
        &["assert"],
        out.is_err_and(|e| e.to_string().contains("awesome-file.sql")),
    );
}
