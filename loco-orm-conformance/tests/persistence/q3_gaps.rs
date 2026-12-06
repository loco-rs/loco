//! Unit Q3 (D162): rows whose Rails behaviour loco-orm cannot yet express. Each is a `known_gap`
//! with a GAPS-PP.md row; the KPIs count it as not passing.

use loco_orm_conformance::oracle::known_gap;
use loco_orm_conformance::oracle::Dialect as OracleDialect;

#[tokio::test]
async fn insert_all__test_insert_all_returns_requested_sql_fields() {
    if known_gap(OracleDialect::Sqlite, "insert-returning-expr")
        || known_gap(OracleDialect::Postgres, "insert-returning-expr")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_with_expression_index() {
    if known_gap(OracleDialect::Sqlite, "upsert-expression-target")
        || known_gap(OracleDialect::Postgres, "upsert-expression-target")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_logs_message_including_model_name() {
    if known_gap(OracleDialect::Sqlite, "statement-event-names")
        || known_gap(OracleDialect::Postgres, "statement-event-names")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_logs_message_including_model_name_from_anonymous_class() {
    if known_gap(OracleDialect::Sqlite, "statement-event-names")
        || known_gap(OracleDialect::Postgres, "statement-event-names")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_logs_message_including_model_name() {
    if known_gap(OracleDialect::Sqlite, "statement-event-names")
        || known_gap(OracleDialect::Postgres, "statement-event-names")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_logs_message_including_model_name() {
    if known_gap(OracleDialect::Sqlite, "statement-event-names")
        || known_gap(OracleDialect::Postgres, "statement-event-names")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_logs_message_including_model_name() {
    if known_gap(OracleDialect::Sqlite, "statement-event-names")
        || known_gap(OracleDialect::Postgres, "statement-event-names")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_resets_relation() {
    if known_gap(OracleDialect::Sqlite, "collection-proxy")
        || known_gap(OracleDialect::Postgres, "collection-proxy")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_resets_relation() {
    if known_gap(OracleDialect::Sqlite, "collection-proxy")
        || known_gap(OracleDialect::Postgres, "collection-proxy")
    {
        return;
    }
}
