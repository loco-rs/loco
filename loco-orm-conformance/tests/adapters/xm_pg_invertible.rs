//! `adapters/postgresql/invertible_migration_test.rb`: an expression index, and a check constraint
//! / foreign key added unvalidated, validated, then migrated back down (D3208).
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn adapters__postgresql__invertible_migration__test_migrate_revert_add_index_with_expression()
{
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    // `ExpressionIndexMigration#change`
    m.apply(|s| {
        s.create_table("settings", |t| {
            t.jsonb("data");
        });
        s.add_index("settings", Vec::<&str>::new())
            .expression("(data->'foo')")
            .using("gin")
            .name("index_settings_data_foo");
    })
    .await
    .unwrap();
    let schema = m.db().schema();
    check("L73", &schema.table_exists("settings").await.unwrap());
    check(
        "L74",
        &schema
            .index_name_exists("settings", "index_settings_data_foo")
            .await
            .unwrap(),
    );
    m.revert_last().await.unwrap();
    check("L79", &schema.table_exists("settings").await.unwrap());
    check(
        "L80",
        &schema
            .index_name_exists("settings", "index_settings_data_foo")
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn adapters__postgresql__invertible_migration__test_migrate_revert_add_and_validate_check_constraint(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    raw::execute("CREATE TABLE settings (value integer)")
        .run(m.db())
        .await
        .unwrap();
    // `AddAndValidateCheckConstraint#change`
    m.apply(|s| {
        s.add_check_not_valid("settings", "positive_value", "value >= 0");
        s.validate_check("settings", "positive_value");
    })
    .await
    .unwrap();
    let schema = m.db().schema();
    check(
        "L123",
        &schema
            .check_constraint_name_exists("settings", "positive_value")
            .await
            .unwrap(),
    );
    m.revert_last().await.unwrap();
    check(
        "L125",
        &schema
            .check_constraint_name_exists("settings", "positive_value")
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn adapters__postgresql__invertible_migration__test_migrate_revert_add_and_validate_foreign_key(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    raw::execute("CREATE TABLE foos (id bigserial PRIMARY KEY)")
        .run(m.db())
        .await
        .unwrap();
    raw::execute("CREATE TABLE bars (id bigserial PRIMARY KEY, foo_id integer)")
        .run(m.db())
        .await
        .unwrap();
    // `AddAndValidateForeignKey#change`
    m.apply(|s| {
        s.add_foreign_key_to("bars", "foos").validate(false);
        s.validate_foreign_key_to("bars", "foos");
    })
    .await
    .unwrap();
    let schema = m.db().schema();
    check(
        "L135",
        &schema.foreign_key_exists("bars", "foos").await.unwrap(),
    );
    m.revert_last().await.unwrap();
    check(
        "L137",
        &schema.foreign_key_exists("bars", "foos").await.unwrap(),
    );
}
