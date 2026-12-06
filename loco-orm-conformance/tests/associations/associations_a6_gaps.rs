//! Rows of unit A6 (D185) that need a composite primary key or `query_constraints`: the
//! fixtures are `Cpk::Order` / `Cpk::Book` / `Sharded::BlogPost` (two-column keys), and a
//! `#[model]` has exactly one key (`persistence-composite-key`, GAPS-PP).
use crate::common::gap;

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_foreign_key_finds_associated_record()
{
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_belongs_to_a_cpk_model_by_id_attribute() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_primary_key_uses_composite_pk_in_sql()
{
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_querying_by_whole_associated_records_using_query_constraints() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_querying_by_single_associated_record_works_using_query_constraints() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_querying_by_relation_with_composite_key() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_has_many_association_with_composite_foreign_key_loads_records() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_belongs_to_with_explicit_composite_foreign_key() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_cpk_model_has_many_records_by_id_attribute() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_has_many_association_from_a_model_with_query_constraints_different_from_the_association(
) {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_model_with_composite_query_constraints_has_many_association_sql() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_polymorphic_belongs_to_uses_parent_query_constraints() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_preloads_model_with_query_constraints_by_explicitly_configured_fk_and_pk(
) {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}
