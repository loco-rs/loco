//! Unit S2 (D120): reflection rows with no loco-orm counterpart, recorded as `known_gap`
//! (rows in `research/orm-eval/state/GAPS-PP.md`).
use loco_orm::migrate::{DatabaseTasks, DbConfig};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn schema_loading__test_basic_model_is_loaded_once() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "schema-cache") {
        return;
    }
    if known_gap(Dialect::Postgres, "schema-cache") {
        return;
    }
}

#[tokio::test]
async fn schema_loading__test_model_with_custom_lock_is_loaded_once() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "schema-cache") {
        return;
    }
    if known_gap(Dialect::Postgres, "schema-cache") {
        return;
    }
}

#[tokio::test]
async fn schema_loading__test_model_with_changed_custom_lock_is_loaded_twice() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "schema-cache") {
        return;
    }
    if known_gap(Dialect::Postgres, "schema-cache") {
        return;
    }
}

#[tokio::test]
async fn schema_loading__test_schema_loading_doesnt_query_when_schema_cache_is_loaded() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "schema-cache") {
        return;
    }
    if known_gap(Dialect::Postgres, "schema-cache") {
        return;
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_dump_schema_cache() {
    let cx = Cx::new(&[]).await;
    let dir = std::env::temp_dir().join(format!("loco-orm-mi-{}-dump-cache", std::process::id()));
    std::fs::remove_dir_all(&dir).unwrap_or_default();
    let tasks = DatabaseTasks::new(&dir);
    let path = dir.join("schema_cache.yml");
    check("L325", &path.is_file());
    tasks
        .dump_schema_cache(cx.db(), &path)
        .await
        .unwrap_or_else(|e| panic!("dump_schema_cache: {e}"));
    check("L327", &path.is_file());
    std::fs::remove_dir_all(&dir).unwrap_or_default();
}

#[tokio::test]
#[allow(unused_variables)]
async fn tasks__database_tasks__test_clear_schema_cache() {
    let cx = Cx::new(&[]).await;
    let dir = std::env::temp_dir().join(format!("loco-orm-mi-{}-clear-cache", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("mkdir: {e}"));
    let path = dir.join("schema_cache.yml");
    std::fs::write(&path, "This is a cache.\n").unwrap_or_else(|e| panic!("write: {e}"));
    check("L341", &path.is_file());
    DatabaseTasks::clear_schema_cache(&path).unwrap_or_else(|e| panic!("clear: {e}"));
    check("L343", &path.is_file());
    std::fs::remove_dir_all(&dir).unwrap_or_default();
}

#[tokio::test]
#[allow(unused_variables)]
async fn tasks__database_tasks__test_cache_dump_default_filename() {
    let cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("db");
    let config = DbConfig::primary("sqlite::memory:");
    check("L353", &tasks.cache_dump_filename(&config, None).to_string_lossy().into_owned());
}

#[tokio::test]
#[allow(unused_variables)]
async fn tasks__database_tasks__test_cache_dump_default_filename_with_custom_db_dir() {
    let cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("my_db");
    let config = DbConfig::primary("sqlite::memory:");
    check("L362", &tasks.cache_dump_filename(&config, None).to_string_lossy().into_owned());
}

#[tokio::test]
#[allow(unused_variables)]
async fn tasks__database_tasks__test_cache_dump_alternate_filename() {
    let cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("db");
    let config = DbConfig::named("alternate", "sqlite::memory:");
    check("L371", &tasks.cache_dump_filename(&config, None).to_string_lossy().into_owned());
}

#[tokio::test]
#[allow(unused_variables)]
async fn tasks__database_tasks__test_cache_dump_filename_with_path_from_db_config() {
    let cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("db");
    let config = DbConfig::primary("sqlite::memory:").schema_cache_path("tmp/something.yml");
    check("L380", &tasks.cache_dump_filename(&config, None).to_string_lossy().into_owned());
}

#[tokio::test]
#[allow(unused_variables)]
async fn tasks__database_tasks__test_cache_dump_filename_with_path_from_the_argument_has_precedence() {
    let cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("db");
    let config = DbConfig::primary("sqlite::memory:").schema_cache_path("tmp/something.yml");
    check("L390", &tasks.cache_dump_filename(&config, Some("tmp/another.yml")).to_string_lossy().into_owned());
}
