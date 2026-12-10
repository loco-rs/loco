//! `adapters/postgresql/invertible_migration_test.rb`, the enum rows (`pg-enum-ddl`):
//! `migrate(:up)` is the step applied and `migrate(:down)` is `revert_last`.
use loco_orm::reflect::{DbDefault, Reflect};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_holds, rails_skipped};
use loco_orm_conformance::prelude::*;

const COLOR: [&str; 2] = ["blue", "green"];

/// `@connection.enum_types`: `[[name, [values]]]`.
async fn enum_types(m: &Mig) -> Vec<(String, Vec<String>)> {
    m.db()
        .schema()
        .enums()
        .await
        .unwrap_or_else(|e| panic!("enums: {e}"))
        .into_iter()
        .map(|e| (e.name, e.values))
        .collect()
}

/// `CreateEnumMigration#change`.
async fn create_enum_up(m: &mut Mig) {
    m.apply(|s| {
        s.create_enum("color", COLOR);
        s.create_table("enums", |t| {
            t.id();
            t.enum_native("best_color", "color")
                .default("blue")
                .not_null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("CreateEnumMigration: {e}"));
}

#[tokio::test]
async fn adapters__postgresql__invertible_migration__test_migrate_revert_create_enum() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    create_enum_up(&mut m).await;
    let c = m
        .db()
        .schema()
        .column("enums", "best_color")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"));
    // `column_exists?(:enums, :best_color, sql_type: "color", default: "blue", null: false)`
    let exists = c.is_some_and(|c| {
        c.sql_type == "color"
            && !c.null
            && matches!(&c.default, Some(DbDefault::Literal(d)) if d == "blue")
    });
    check("L87", &exists);
    check("L88", &enum_types(&m).await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("revert: {e}"));
    check("L92", &m.catalog().table_exists("enums").await);
    check("L93", &enum_types(&m).await);
}

#[tokio::test]
async fn adapters__postgresql__invertible_migration__test_migrate_revert_drop_enum() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    check("L97", &enum_types(&m).await);
    // `DropEnumMigration`: `drop_enum :color, ["blue", "green"], if_exists: true`
    let up = m
        .apply(|s| s.drop_enum_if_exists("color", COLOR))
        .await;
    check_holds("L99", up.is_ok());
    check("L100", &enum_types(&m).await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("revert: {e}"));
    check("L103", &enum_types(&m).await);
}

#[tokio::test]
async fn adapters__postgresql__invertible_migration__test_migrate_revert_rename_enum_value() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    create_enum_up(&mut m).await;
    check("L108", &enum_types(&m).await);
    m.apply(|s| s.rename_enum_value("color", "blue", "red"))
        .await
        .unwrap_or_else(|e| panic!("RenameEnumValueMigration: {e}"));
    check("L111", &enum_types(&m).await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("revert: {e}"));
    check("L114", &enum_types(&m).await);
}
