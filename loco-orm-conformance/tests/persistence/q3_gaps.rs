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
async fn insert_all__test_insert_all_and_upsert_all_with_aliased_attributes() {
    if known_gap(OracleDialect::Sqlite, "insert-returning-columns")
        || known_gap(OracleDialect::Postgres, "insert-returning-columns")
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
async fn insert_all__test_upsert_and_db_warnings() {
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
async fn insert_all__test_upsert_all_does_not_update_readonly_attributes() {
    if known_gap(OracleDialect::Sqlite, "attr-readonly")
        || known_gap(OracleDialect::Postgres, "attr-readonly")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_implicitly_set_timestamps_on_create_when_model_record_timestamps_is_true_but_overridden(
) {
    if known_gap(OracleDialect::Sqlite, "bulk-record-timestamps")
        || known_gap(OracleDialect::Postgres, "bulk-record-timestamps")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_implicitly_set_timestamps_on_create_when_model_record_timestamps_is_false(
) {
    if known_gap(OracleDialect::Sqlite, "bulk-record-timestamps")
        || known_gap(OracleDialect::Postgres, "bulk-record-timestamps")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_timestamps_on_create_when_model_record_timestamps_is_false_but_overridden(
) {
    if known_gap(OracleDialect::Sqlite, "bulk-record-timestamps")
        || known_gap(OracleDialect::Postgres, "bulk-record-timestamps")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_implicitly_set_timestamps_on_update_when_model_record_timestamps_is_true_but_overridden(
) {
    if known_gap(OracleDialect::Sqlite, "bulk-record-timestamps")
        || known_gap(OracleDialect::Postgres, "bulk-record-timestamps")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_implicitly_set_timestamps_on_update_when_model_record_timestamps_is_false(
) {
    if known_gap(OracleDialect::Sqlite, "bulk-record-timestamps")
        || known_gap(OracleDialect::Postgres, "bulk-record-timestamps")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_timestamps_on_update_when_model_record_timestamps_is_false_but_overridden(
) {
    if known_gap(OracleDialect::Sqlite, "bulk-record-timestamps")
        || known_gap(OracleDialect::Postgres, "bulk-record-timestamps")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_timestamps_even_when_columns_are_aliased() {
    if known_gap(OracleDialect::Sqlite, "bulk-record-timestamps")
        || known_gap(OracleDialect::Postgres, "bulk-record-timestamps")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_on_relation() {
    if known_gap(OracleDialect::Sqlite, "association-insert-all")
        || known_gap(OracleDialect::Postgres, "association-insert-all")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_on_relation_precedence() {
    if known_gap(OracleDialect::Sqlite, "association-insert-all")
        || known_gap(OracleDialect::Postgres, "association-insert-all")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_create_with() {
    if known_gap(OracleDialect::Sqlite, "create-with-bulk")
        || known_gap(OracleDialect::Postgres, "create-with-bulk")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_has_many_through() {
    if known_gap(OracleDialect::Sqlite, "association-insert-all")
        || known_gap(OracleDialect::Postgres, "association-insert-all")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_on_relation() {
    if known_gap(OracleDialect::Sqlite, "association-insert-all")
        || known_gap(OracleDialect::Postgres, "association-insert-all")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_on_relation_precedence() {
    if known_gap(OracleDialect::Sqlite, "association-insert-all")
        || known_gap(OracleDialect::Postgres, "association-insert-all")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_create_with() {
    if known_gap(OracleDialect::Sqlite, "create-with-bulk")
        || known_gap(OracleDialect::Postgres, "create-with-bulk")
    {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_has_many_through() {
    if known_gap(OracleDialect::Sqlite, "association-insert-all")
        || known_gap(OracleDialect::Postgres, "association-insert-all")
    {
        return;
    }
}
