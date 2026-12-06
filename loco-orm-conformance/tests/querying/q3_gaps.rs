//! Unit Q3 (D162): rows whose Rails behaviour loco-orm cannot yet express. Each is a `known_gap`
//! with a GAPS-PP.md row; the KPIs count it as not passing.

use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::oracle::known_gap;

#[tokio::test]
async fn relations__test_preloading_with_associations_default_scopes_and_merges() {
    if known_gap(OracleDialect::Sqlite, "preload-default-scope-merge") || known_gap(OracleDialect::Postgres, "preload-default-scope-merge") {
        return;
    }
}

#[tokio::test]
async fn relations__test_create_with_polymorphic_association() {
    if known_gap(OracleDialect::Sqlite, "create-with-polymorphic-where") || known_gap(OracleDialect::Postgres, "create-with-polymorphic-where") {
        return;
    }
}

#[tokio::test]
async fn relations__test_create_with_nested_attributes() {
    if known_gap(OracleDialect::Sqlite, "create-with-nested-attributes") || known_gap(OracleDialect::Postgres, "create-with-nested-attributes") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_group_by() {
    if known_gap(OracleDialect::Sqlite, "update-all-grouped") || known_gap(OracleDialect::Postgres, "update-all-grouped") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_one_joined_table() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr") || known_gap(OracleDialect::Postgres, "update-all-joined-expr") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_a_through_join() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr") || known_gap(OracleDialect::Postgres, "update-all-joined-expr") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_dynamic_update_all_with_two_joins_on_the_target() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr") || known_gap(OracleDialect::Postgres, "update-all-joined-expr") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_left_outer_joins_can_reference_joined_table() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr") || known_gap(OracleDialect::Postgres, "update-all-joined-expr") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_string_joins_can_reference_joined_table() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr") || known_gap(OracleDialect::Postgres, "update-all-joined-expr") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_self_left_joins_can_reference_joined_table() {
    if known_gap(OracleDialect::Sqlite, "update-all-joined-expr") || known_gap(OracleDialect::Postgres, "update-all-joined-expr") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_touch_all_updates_records_timestamps() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns") || known_gap(OracleDialect::Postgres, "touch-all-columns") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_touch_all_with_custom_timestamp() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns") || known_gap(OracleDialect::Postgres, "touch-all-columns") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_touch_all_with_aliased_for_update_timestamp() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns") || known_gap(OracleDialect::Postgres, "touch-all-columns") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_touch_all_with_given_time() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns") || known_gap(OracleDialect::Postgres, "touch-all-columns") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_on_relation() {
    if known_gap(OracleDialect::Sqlite, "relation-update-callbacks") || known_gap(OracleDialect::Postgres, "relation-update-callbacks") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_with_ids_on_relation() {
    if known_gap(OracleDialect::Sqlite, "relation-update-callbacks") || known_gap(OracleDialect::Postgres, "relation-update-callbacks") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_bang_on_relation() {
    if known_gap(OracleDialect::Sqlite, "relation-update-callbacks") || known_gap(OracleDialect::Postgres, "relation-update-callbacks") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_touch_all_cares_about_optimistic_locking() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns") || known_gap(OracleDialect::Postgres, "touch-all-columns") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_klass_level_touch_all() {
    if known_gap(OracleDialect::Sqlite, "touch-all-columns") || known_gap(OracleDialect::Postgres, "touch-all-columns") {
        return;
    }
}

#[tokio::test]
async fn relation__update_all__test_update_all_composite_model_with_join_subquery() {
    if known_gap(OracleDialect::Sqlite, "persistence-composite-key") || known_gap(OracleDialect::Postgres, "persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn relations__test_find_with_readonly_option() {
    if known_gap(OracleDialect::Sqlite, "readonly-records") || known_gap(OracleDialect::Postgres, "readonly-records") {
        return;
    }
}

#[tokio::test]
async fn relations__test_first_or_initialize() {
    if known_gap(OracleDialect::Sqlite, "find-or-initialize") || known_gap(OracleDialect::Postgres, "find-or-initialize") {
        return;
    }
}

#[tokio::test]
async fn relations__test_first_or_initialize_with_no_parameters() {
    if known_gap(OracleDialect::Sqlite, "find-or-initialize") || known_gap(OracleDialect::Postgres, "find-or-initialize") {
        return;
    }
}

#[tokio::test]
async fn relations__test_first_or_initialize_with_block() {
    if known_gap(OracleDialect::Sqlite, "find-or-initialize") || known_gap(OracleDialect::Postgres, "find-or-initialize") {
        return;
    }
}

#[tokio::test]
async fn relations__test_find_or_initialize_by() {
    if known_gap(OracleDialect::Sqlite, "find-or-initialize") || known_gap(OracleDialect::Postgres, "find-or-initialize") {
        return;
    }
}

#[tokio::test]
async fn relations__test_find_or_initialize_by_with_block() {
    if known_gap(OracleDialect::Sqlite, "find-or-initialize") || known_gap(OracleDialect::Postgres, "find-or-initialize") {
        return;
    }
}

#[tokio::test]
async fn relations__test_find_or_initialize_by_with_cpk_association() {
    if known_gap(OracleDialect::Sqlite, "find-or-initialize") || known_gap(OracleDialect::Postgres, "find-or-initialize") {
        return;
    }
}

#[tokio::test]
async fn relations__test_build() {
    if known_gap(OracleDialect::Sqlite, "relation-new") || known_gap(OracleDialect::Postgres, "relation-new") {
        return;
    }
}

#[tokio::test]
async fn relations__test_new_with_array() {
    if known_gap(OracleDialect::Sqlite, "relation-new") || known_gap(OracleDialect::Postgres, "relation-new") {
        return;
    }
}

#[tokio::test]
async fn relations__test_build_with_array() {
    if known_gap(OracleDialect::Sqlite, "relation-new") || known_gap(OracleDialect::Postgres, "relation-new") {
        return;
    }
}
