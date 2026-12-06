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
async fn relations__test_create_with_polymorphic_association() {
    if known_gap(OracleDialect::Sqlite, "create-with-polymorphic-where")
        || known_gap(OracleDialect::Postgres, "create-with-polymorphic-where")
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
async fn relations__test_order_using_scoping() {
    if known_gap(OracleDialect::Sqlite, "scoping-merge-order")
        || known_gap(OracleDialect::Postgres, "scoping-merge-order")
    {
        return;
    }
}

#[tokio::test]
async fn relations__test_unscope_with_subquery() {
    if known_gap(OracleDialect::Sqlite, "unscope-relation-records")
        || known_gap(OracleDialect::Postgres, "unscope-relation-records")
    {
        return;
    }
}

#[tokio::test]
async fn relations__test_unscope_with_merge() {
    if known_gap(OracleDialect::Sqlite, "unscope-relation-records")
        || known_gap(OracleDialect::Postgres, "unscope-relation-records")
    {
        return;
    }
}

#[tokio::test]
async fn relations__test_unscope_with_aliased_column() {
    if known_gap(OracleDialect::Sqlite, "unscope-relation-records")
        || known_gap(OracleDialect::Postgres, "unscope-relation-records")
    {
        return;
    }
}

#[tokio::test]
async fn relations__test_unscope_with_table_name_qualified_column() {
    if known_gap(OracleDialect::Sqlite, "unscope-relation-records")
        || known_gap(OracleDialect::Postgres, "unscope-relation-records")
    {
        return;
    }
}

#[tokio::test]
async fn relations__test_unscope_with_table_name_qualified_hash() {
    if known_gap(OracleDialect::Sqlite, "unscope-relation-records")
        || known_gap(OracleDialect::Postgres, "unscope-relation-records")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_group_by() {
    if known_gap(OracleDialect::Sqlite, "update-all-grouped")
        || known_gap(OracleDialect::Postgres, "update-all-grouped")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_one_joined_table() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr")
        || known_gap(OracleDialect::Postgres, "update-all-joined-expr")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_a_through_join() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr")
        || known_gap(OracleDialect::Postgres, "update-all-joined-expr")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_one_join_on_the_target_and_one_indirect_join(
) {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr")
        || known_gap(OracleDialect::Postgres, "update-all-joined-expr")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_two_joins_on_the_target() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr")
        || known_gap(OracleDialect::Postgres, "update-all-joined-expr")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_left_outer_joins_can_reference_joined_table() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr")
        || known_gap(OracleDialect::Postgres, "update-all-joined-expr")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_string_joins_can_reference_joined_table() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr")
        || known_gap(OracleDialect::Postgres, "update-all-joined-expr")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_self_left_joins_can_reference_joined_table() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr")
        || known_gap(OracleDialect::Postgres, "update-all-joined-expr")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_left_joins_composite_primary_key_can_reference_joined_table(
) {
    if known_gap(OracleDialect::Sqlite, "persistence-composite-key")
        || known_gap(OracleDialect::Postgres, "persistence-composite-key")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_touch_all_updates_records_timestamps() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns")
        || known_gap(OracleDialect::Postgres, "touch-all-columns")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_touch_all_with_custom_timestamp() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns")
        || known_gap(OracleDialect::Postgres, "touch-all-columns")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_touch_all_with_aliased_for_update_timestamp() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns")
        || known_gap(OracleDialect::Postgres, "touch-all-columns")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_touch_all_with_given_time() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns")
        || known_gap(OracleDialect::Postgres, "touch-all-columns")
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
async fn relation__update_all__test_touch_all_cares_about_optimistic_locking() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns")
        || known_gap(OracleDialect::Postgres, "touch-all-columns")
    {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_klass_level_touch_all() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns")
        || known_gap(OracleDialect::Postgres, "touch-all-columns")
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
