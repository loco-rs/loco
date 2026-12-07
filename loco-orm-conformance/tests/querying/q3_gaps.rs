//! Unit Q3 (D162): rows whose Rails behaviour loco-orm cannot yet express. Each is a `known_gap`
//! with a GAPS-PP.md row; the KPIs count it as not passing.

use loco_orm_conformance::oracle::known_gap;
use loco_orm_conformance::oracle::Dialect as OracleDialect;

#[tokio::test]
async fn relations__test_preloading_with_associations_default_scopes_and_merges() {
    if known_gap(OracleDialect::Sqlite, "preload-default-scope-merge")
        || known_gap(OracleDialect::Postgres, "preload-default-scope-merge")
    {
        return;
    }
}

#[tokio::test]
async fn relations__test_create_with_nested_attributes() {
    if known_gap(OracleDialect::Sqlite, "create-with-nested-attributes")
        || known_gap(OracleDialect::Postgres, "create-with-nested-attributes")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_on_relation() {
    if known_gap(OracleDialect::Sqlite, "relation-update-callbacks")
        || known_gap(OracleDialect::Postgres, "relation-update-callbacks")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_with_ids_on_relation() {
    if known_gap(OracleDialect::Sqlite, "relation-update-callbacks")
        || known_gap(OracleDialect::Postgres, "relation-update-callbacks")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_bang_on_relation() {
    if known_gap(OracleDialect::Sqlite, "relation-update-callbacks")
        || known_gap(OracleDialect::Postgres, "relation-update-callbacks")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_composite_model_with_join_subquery() {
    if known_gap(OracleDialect::Sqlite, "persistence-composite-key")
        || known_gap(OracleDialect::Postgres, "persistence-composite-key")
    {
        return;
    }
}

#[tokio::test]
async fn relations__test_find_with_readonly_option() {
    if known_gap(OracleDialect::Sqlite, "readonly-records")
        || known_gap(OracleDialect::Postgres, "readonly-records")
    {
        return;
    }
}

#[tokio::test]
// `Cpk::Book.find_or_initialize_by(order: order2)`: a `belongs_to :order` over the composite
// foreign key `(shop_id, order_id)`; a relation here has one key column (GAPS-PP `composite-key-writer`).
async fn relations__test_find_or_initialize_by_with_cpk_association() {
    if known_gap(OracleDialect::Sqlite, "composite-key-writer")
        || known_gap(OracleDialect::Postgres, "composite-key-writer")
    {
        return;
    }
}

