//! `migration/compatibility_test.rb`.
//!
//! `Migration[x.y]` is Rails' versioned-behaviour switch; loco-orm has one behaviour
//! (D66/D67 rule 8), so a compatibility row is ported when its assertion also holds
//! for current behaviour. The helper's `testings` table is created first.
//! loco-orm columns are NOT NULL unless `.null()`, and `create_table` adds no `id`.
use crate::migration__column_attributes::declared_type;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

/// `setup`: `testings (foo string(5), bar string(100))`.
async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("foo").limit(5).null();
            t.string("bar").limit(100).null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `column_exists?(table, name, precision: 6)`: the `(n)` of the declared type, or
/// PostgreSQL's default of 6 for a timestamp that names none.
async fn precision_6(m: &mut Mig, table: &str, name: &str) -> bool {
    let Some(ty) = declared_type(m, table, name).await else {
        return false;
    };
    match ty.split_once('(').and_then(|(_, r)| r.split_once(')')) {
        Some((n, _)) => n.trim() == "6",
        None => ty.starts_with("timestamp"),
    }
}

#[tokio::test]
async fn migration__compatibility__test_timestamps_sets_default_precision_on_create_table() {
    if known_gap(Dialect::Sqlite, "sqlite-datetime-declared-type") {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("more_testings", |t| {
            t.id();
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check(
        "L307",
        &precision_6(&mut m, "more_testings", "created_at").await,
    );
    check(
        "L308",
        &precision_6(&mut m, "more_testings", "updated_at").await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_invert_rename_table_on_7_0() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("more_testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.rename_table("more_testings", "new_more_testings");
    })
    .await
    .unwrap_or_else(|e| panic!("rename_table: {e}"));
    check("L560", &m.catalog().table_exists("new_more_testings").await);
    check("L561", &m.catalog().table_exists("more_testings").await);

    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("revert: {e}"));
    check("L564", &m.catalog().table_exists("new_more_testings").await);
    check("L565", &m.catalog().table_exists("more_testings").await);
}

#[tokio::test]
async fn migration__compatibility__test_change_column_null_with_boolean_arguments_does_not_raise_in_old_rails_versions(
) {
    let m = setup().await;
    let mut m = m;
    // `add_column :testings, :name, :string; change_column_null :testings, :name, false`
    // (`assert_nothing_raised`: the migration must simply succeed).
    m.apply(|s| {
        s.add_column("testings", "name", |c| {
            c.string().null();
        });
        s.change_null("testings", "name", false);
    })
    .await
    .unwrap_or_else(|e| panic!("change_null: {e}"));
    let r = m.execute("INSERT INTO testings (name) VALUES (NULL)").await;
    check_err("L609", &r);
}

#[tokio::test]
async fn migration__compatibility__test_remove_foreign_key_on_8_1() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("sub_testings", |t| {
            t.id();
            t.references("testing_id", "testings");
            t.references("experiment_id", "testings");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    // `t.remove_foreign_key :testings` (by table, then by `column: :experiment_id`):
    // `change_table` has no `remove_foreign_key` (GAPS-PP), so the schema-level call
    // removes both keys.
    m.apply(|s| {
        s.remove_foreign_key("sub_testings", "testing_id", "testings", "id");
        s.remove_foreign_key("sub_testings", "experiment_id", "testings", "id");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    let keys = crate::catx::foreign_keys(&mut m, "sub_testings").await;
    check("L685", &keys.len());
}

#[tokio::test]
async fn migration__compatibility__test_datetime_sets_precision_6_on_create_table() {
    if known_gap(Dialect::Sqlite, "sqlite-datetime-declared-type") {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("more_testings", |t| {
            t.id();
            t.datetime("published_at").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check(
        "L894",
        &precision_6(&mut m, "more_testings", "published_at").await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_datetime_sets_precision_6_on_change_table() {
    if known_gap(Dialect::Sqlite, "sqlite-datetime-declared-type") {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("more_testings", |t| {
            t.id();
            t.datetime("published_at").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    // `t.change :published_at, :datetime, default: Time.now`.
    m.apply(|s| {
        s.change_table("more_testings", |t| {
            t.change("published_at", |c| {
                c.datetime().null();
            });
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    check(
        "L878",
        &precision_6(&mut m, "more_testings", "published_at").await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_datetime_sets_precision_6_on_change_column() {
    if known_gap(Dialect::Sqlite, "sqlite-datetime-declared-type") {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("more_testings", |t| {
            t.id();
            t.date("published_at").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.change_column("more_testings", "published_at", |c| {
            c.datetime().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    check(
        "L916",
        &precision_6(&mut m, "more_testings", "published_at").await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_change_table_with_polymorphic_reference_uses_all_column_names_in_index(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.change_table("testings", |t| {
            t.morph("widget");
            t.morph("gizmo");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    // Rails names the index `index_testings_on_widget_type_and_widget_id`; loco-orm
    // derives `idx_testings_widget_type_widget_id`. Both are on the two columns.
    check(
        "L1061",
        &m.catalog()
            .index_exists("testings", &["widget_type", "widget_id"])
            .await,
    );
    check(
        "L1062",
        &m.catalog()
            .index_exists("testings", &["gizmo_type", "gizmo_id"])
            .await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_create_join_table_with_polymorphic_reference_uses_all_column_names_in_index(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_join_table("more", "testings", |t| {
            t.morph("widget");
            t.morph("gizmo");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_join_table: {e}"));
    // Index names differ (`idx_more_testings_widget_type_widget_id`); both are on
    // the two columns, as in the `change_table` row.
    check(
        "L1077",
        &m.catalog()
            .index_exists("more_testings", &["widget_type", "widget_id"])
            .await,
    );
    check(
        "L1078",
        &m.catalog()
            .index_exists("more_testings", &["gizmo_type", "gizmo_id"])
            .await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_polymorphic_add_reference_uses_all_column_names_in_index() {
    let mut m = setup().await;
    // `add_reference :testings, :widget, polymorphic: true, index: true` is
    // `add_morph`; Rails' reference columns accept NULL.
    m.apply(|s| {
        s.add_morph("testings", "widget", |r| {
            r.null();
        });
        s.add_morph("testings", "gizmo", |r| {
            r.null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_morph: {e}"));
    check(
        "L1093",
        &m.catalog()
            .index_exists("testings", &["widget_type", "widget_id"])
            .await,
    );
    check(
        "L1094",
        &m.catalog()
            .index_exists("testings", &["gizmo_type", "gizmo_id"])
            .await,
    );
}
