//! Unit S2 (D120): reflection rows with no loco-orm counterpart, recorded as `known_gap`
//! (rows in `research/orm-eval/state/GAPS-PP.md`).
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn active_record_schema__test_normalize_version() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "normalize-migration-number") {
        return;
    }
    if known_gap(Dialect::Postgres, "normalize-migration-number") {
        return;
    }
}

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
async fn tasks__database_tasks__test_clear_schema_cache() {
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
async fn tasks__database_tasks__test_cache_dump_default_filename() {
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
async fn tasks__database_tasks__test_cache_dump_default_filename_with_custom_db_dir() {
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
async fn tasks__database_tasks__test_cache_dump_alternate_filename() {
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
async fn tasks__database_tasks__test_cache_dump_filename_with_path_from_db_config() {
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
async fn tasks__database_tasks__test_cache_dump_filename_with_path_from_the_argument_has_precedence() {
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
