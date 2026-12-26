//! `tasks/database_tasks_test.rb`, the `create_current` / `drop_current` rows (unit XE, D2400). Rails stubs
//! `DatabaseTasks.create` and asserts it was called with each configuration of the environments a task covers;
//! here the databases are SQLite files in a scratch directory and the assertion is which files exist
//! afterwards (Rails' `development` task covers `test` too, unless `SKIP_TEST_DATABASE`).
use loco_orm::migrate::{DatabaseTasks, DbConfig, EnvConfigs};
use loco_orm::Db;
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
            dbs.push(DbConfig::named(
                name,
                &format!("sqlite://{}", file.display()),
            ));
            files.push((env, file));
        }
        configs = configs.env(env, dbs);
    }
    World { configs, files }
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
    DatabaseTasks::create_current(&w.configs, "test", false)
        .await
        .unwrap();
    check_held("L582", &["assert"], existing(&w, &["test"]));
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_current_environment_database_with_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("es_current_environment_database_with_url", false);
    DatabaseTasks::create_current(&w.configs, "production", false)
        .await
        .unwrap();
    check_held("L596", &["assert"], existing(&w, &["production"]));
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_test_and_development_databases_when_env_was_not_specified(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("ent_databases_when_env_was_not_specified", false);
    DatabaseTasks::create_current(&w.configs, "development", false)
        .await
        .unwrap();
    check_held("L49", &["assert"], existing(&w, &["development", "test"]));
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_test_and_development_databases_when_rails_env_is_development(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("_databases_when_rails_env_is_development", false);
    DatabaseTasks::create_current(&w.configs, "development", false)
        .await
        .unwrap();
    check_held("L49", &["assert"], existing(&w, &["development", "test"]));
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_development_database_without_test_database_when_skip_test_database(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("ut_test_database_when_skip_test_database", false);
    DatabaseTasks::create_current(&w.configs, "development", true)
        .await
        .unwrap();
    check_held("L49", &["assert"], existing(&w, &["development"]));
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
    // The connection for each environment's database opens.
    let mut opened = true;
    for (e, file) in &w.files {
        if ["development", "test"].contains(e) {
            opened &= Db::connect(&format!("sqlite://{}", file.display()))
                .await
                .is_ok();
        }
    }
    check_held("L669", &["assert"], opened);
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_current_environment_database_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("t_creates_current_environment_database_2", true);
    DatabaseTasks::create_current(&w.configs, "test", false)
        .await
        .unwrap();
    check_held("L49", &["assert"], existing(&w, &["test"]));
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_current_environment_database_with_url_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("_current_environment_database_with_url_2", true);
    DatabaseTasks::create_current(&w.configs, "production", false)
        .await
        .unwrap();
    check_held("L49", &["assert"], existing(&w, &["production"]));
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_test_and_development_databases_when_env_was_not_specified_2(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("t_databases_when_env_was_not_specified_2", true);
    DatabaseTasks::create_current(&w.configs, "development", false)
        .await
        .unwrap();
    check_held("L49", &["assert"], existing(&w, &["development", "test"]));
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_test_and_development_databases_when_rails_env_is_development_2(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("atabases_when_rails_env_is_development_2", true);
    DatabaseTasks::create_current(&w.configs, "development", false)
        .await
        .unwrap();
    check_held("L49", &["assert"], existing(&w, &["development", "test"]));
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
    // The connection for each environment's database opens.
    let mut opened = true;
    for (e, file) in &w.files {
        if ["development", "test"].contains(e) {
            opened &= Db::connect(&format!("sqlite://{}", file.display()))
                .await
                .is_ok();
        }
    }
    check_held("L772", &["assert"], opened);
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
    DatabaseTasks::drop_current(&w.configs, "test", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["test"].contains(e))
        .collect();
    check_held("L888", &["assert"], existing(&w, &remaining));
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_current_environment_database_with_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("ps_current_environment_database_with_url", false);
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
    DatabaseTasks::drop_current(&w.configs, "production", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["production"].contains(e))
        .collect();
    check_held("L902", &["assert"], existing(&w, &remaining));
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
    DatabaseTasks::drop_current(&w.configs, "development", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["development", "test"].contains(e))
        .collect();
    check_held("L49", &["assert"], existing(&w, &remaining));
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
    DatabaseTasks::drop_current(&w.configs, "development", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["development", "test"].contains(e))
        .collect();
    check_held("L49", &["assert"], existing(&w, &remaining));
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
    DatabaseTasks::drop_current(&w.configs, "test", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["test"].contains(e))
        .collect();
    check_held("L49", &["assert"], existing(&w, &remaining));
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_current_environment_database_with_url_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("_current_environment_database_with_url_2", true);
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
    DatabaseTasks::drop_current(&w.configs, "production", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["production"].contains(e))
        .collect();
    check_held("L49", &["assert"], existing(&w, &remaining));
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
    DatabaseTasks::drop_current(&w.configs, "development", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["development", "test"].contains(e))
        .collect();
    check_held("L49", &["assert"], existing(&w, &remaining));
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
    DatabaseTasks::drop_current(&w.configs, "development", false)
        .await
        .unwrap();
    let remaining: Vec<&str> = ENVS
        .iter()
        .copied()
        .filter(|e| !["development", "test"].contains(e))
        .collect();
    check_held("L49", &["assert"], existing(&w, &remaining));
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
    check_held(
        "L1290",
        &["assert"],
        Db::connect(&format!("sqlite://{}", prod.display()))
            .await
            .is_ok(),
    );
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
    DatabaseTasks::truncate_current(&w.configs, env)
        .await
        .unwrap();
    let mut ok = true;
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

#[tokio::test]
async fn tasks__database_tasks__test_charset_current() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("charset_current", false);
    let config = w.configs.for_env("production", None)[0];
    check_held(
        "L1498",
        &["assert"],
        DatabaseTasks::charset(config).await.is_ok(),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_collation_current() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let w = world("collation_current", false);
    let config = w.configs.for_env("production", None)[0];
    check_held(
        "L1531",
        &["assert"],
        DatabaseTasks::collation(config).await.is_ok(),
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
