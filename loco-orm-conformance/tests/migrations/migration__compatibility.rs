//! `migration/compatibility_test.rb`.
//!
//! `Migration[x.y]` is Rails' versioned-behaviour switch, `Schema::compat` here. The helper's `testings` table is created first.
//! loco-orm columns are NOT NULL unless `.null()`, and `create_table` adds no `id`.
use crate::migration__column_attributes::{db_column, declared_type};
use loco_orm::reflect::{DbColumnType, Reflect};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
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

/// `column_exists?(table, name, precision: 6)`.
async fn precision_6(m: &Mig, table: &str, name: &str) -> bool {
    db_column(m, table, name).await.precision == Some(6)
}

#[tokio::test]
async fn migration__compatibility__test_timestamps_sets_default_precision_on_create_table() {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V6_1);
        s.create_table("more_testings", |t| {
            t.id();
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check(
        "L307",
        &precision_6(&m, "more_testings", "created_at").await,
    );
    check(
        "L308",
        &precision_6(&m, "more_testings", "updated_at").await,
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
        s.compat(Compat::V7_0);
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

/// `TestModel`, with the `name` its two tests add.
#[model(table_name = "testings")]
struct NamedTesting {
    id: Id<NamedTesting>,
    name: Option<String>,
}

/// `TestModel.create!(name: nil)`.
async fn create_unnamed(m: &Mig) -> loco_orm::Result<NamedTesting> {
    NamedTesting::new()
        .set(NamedTesting::name, None::<String>)
        .create()
        .on(m.db())
        .await
}

#[tokio::test]
async fn migration__compatibility__test_change_column_null_with_boolean_arguments_does_not_raise_in_old_rails_versions(
) {
    let mut m = setup().await;
    let r = m
        .apply(|s| {
            s.compat(Compat::V7_0);
            s.add_column("testings", "name", |c| {
                c.string().null();
            });
            s.change_column_null("testings", "name", false);
        })
        .await;
    check_holds("L606", r.is_ok());
    check_err("L609", &create_unnamed(&m).await);
}

#[tokio::test]
async fn migration__compatibility__test_remove_foreign_key_on_8_1() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("sub_testings", |t| {
            t.id();
            t.references("testing_id", "testings").foreign_key(true);
            t.references("experiment_id", "testings").foreign_key(true);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.change_table("sub_testings", |t| {
            t.remove_foreign_key("testings");
            t.remove_foreign_key("testings").column("experiment_id");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    let keys = crate::catx::foreign_keys(&mut m, "sub_testings").await;
    check("L685", &keys.len());
}

#[tokio::test]
async fn migration__compatibility__test_datetime_sets_precision_6_on_create_table() {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V7_0);
        s.create_table("more_testings", |t| {
            t.id();
            t.datetime("published_at").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check(
        "L894",
        &precision_6(&m, "more_testings", "published_at").await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_datetime_sets_precision_6_on_change_table() {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V7_0);
        s.create_table("more_testings", |t| {
            t.id();
            t.datetime("published_at").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let now = time_now(&m);
    m.apply(move |s| {
        s.compat(Compat::V7_0);
        s.change_table("more_testings", |t| {
            t.change("published_at", |c| {
                c.datetime().default(now);
            });
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    check(
        "L878",
        &precision_6(&m, "more_testings", "published_at").await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_datetime_sets_precision_6_on_change_column() {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V7_0);
        s.create_table("more_testings", |t| {
            t.id();
            t.date("published_at").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.compat(Compat::V7_0);
        s.change_column("more_testings", "published_at", |c| {
            c.datetime();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    check(
        "L916",
        &precision_6(&m, "more_testings", "published_at").await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_change_table_with_polymorphic_reference_uses_all_column_names_in_index(
) {
    if known_gap(OracleDialect::Sqlite, "legacy-morph-index-name") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "legacy-morph-index-name") {
        return;
    }
    let mut m = Mig::new().await;
    for (level, class) in POLYMORPHIC {
        use_class(class);
        testings_with_id(&mut m).await;
        m.apply(move |s| {
            s.compat(level);
            s.change_table("testings", |t| {
                t.morph("widget").null().index(true);
                t.morph("gizmo").null().index(true);
            });
        })
        .await
        .unwrap_or_else(|e| panic!("change_table: {e}"));
        check("L1061", &polymorphic_index(&m, "testings", "widget").await);
        check("L1062", &polymorphic_index(&m, "testings", "gizmo").await);
        drop_again(&mut m, "testings").await;
    }
}

#[tokio::test]
async fn migration__compatibility__test_create_join_table_with_polymorphic_reference_uses_all_column_names_in_index(
) {
    if known_gap(OracleDialect::Sqlite, "legacy-morph-index-name") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "legacy-morph-index-name") {
        return;
    }
    let mut m = Mig::new().await;
    for (level, class) in POLYMORPHIC {
        use_class(class);
        m.apply(move |s| {
            s.compat(level);
            s.create_join_table("more", "testings", |t| {
                t.morph("widget").null().index(true);
                t.morph("gizmo").null().index(true);
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create_join_table: {e}"));
        check(
            "L1077",
            &polymorphic_index(&m, "more_testings", "widget").await,
        );
        check(
            "L1078",
            &polymorphic_index(&m, "more_testings", "gizmo").await,
        );
        drop_again(&mut m, "more_testings").await;
    }
}

/// `connection.create_table :testings, if_not_exists: true`.
async fn testings_with_id(m: &mut Mig) {
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
}

#[tokio::test]
async fn migration__compatibility__test_polymorphic_add_reference_uses_all_column_names_in_index() {
    let mut m = Mig::new().await;
    for (level, class) in POLYMORPHIC {
        use_class(class);
        testings_with_id(&mut m).await;
        // `add_reference :testings, :widget, polymorphic: true, index: true` is `add_morph`.
        m.apply(move |s| {
            s.compat(level);
            s.add_morph("testings", "widget", |r| {
                r.null().index(true);
            });
            s.add_morph("testings", "gizmo", |r| {
                r.null().index(true);
            });
        })
        .await
        .unwrap_or_else(|e| panic!("add_morph: {e}"));
        check("L1093", &polymorphic_index(&m, "testings", "widget").await);
        check("L1094", &polymorphic_index(&m, "testings", "gizmo").await);
        drop_again(&mut m, "testings").await;
    }
}

// ---- `if_exists` / `if_not_exists` on `Migration[7.0]` (D229) ----------------------------

#[tokio::test]
async fn migration__compatibility__test_disable_extension_on_7_0() {
    // Rails guard: migration/compatibility_test.rb:614 `if current_adapter?(:PostgreSQLAdapter)` around the test; the manifest row says `dialects = ["postgres"]`.
    if rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Postgres, "legacy-disable-extension-cascade") {
        return;
    }
    let mut m = setup().await;
    // The scratch schema is the whole search path, so a `citext` installed in `public` (for
    // the other tests) is out of sight: drop it and put it back at the end.
    let was_installed = crate::catx::extension_enabled(&mut m, "citext").await;
    m.execute("DROP EXTENSION IF EXISTS citext CASCADE")
        .await
        .unwrap_or_else(|e| panic!("setup: {e}"));
    // `enable_extension!(:hstore, connection)`. citext stands in for hstore: the extension
    // is database-wide, and the invertible-migration test toggles hstore in another process.
    m.apply(|s| s.enable_extension("citext"))
        .await
        .unwrap_or_else(|e| panic!("enable_extension: {e}"));
    // `Migration[7.0]`'s `disable_extension` drops the column of the extension's type with it.
    let r = m
        .apply(|s| {
            s.compat(Compat::V7_0);
            s.add_column("testings", "settings", |c| {
                c.citext().null();
            });
            s.disable_extension("citext");
        })
        .await;
    let enabled = crate::catx::extension_enabled(&mut m, "citext").await;
    m.execute("DROP EXTENSION IF EXISTS citext CASCADE")
        .await
        .unwrap_or_else(|e| panic!("teardown: {e}"));
    if was_installed {
        m.execute("CREATE EXTENSION IF NOT EXISTS citext SCHEMA public")
            .await
            .unwrap_or_else(|e| panic!("restore citext: {e}"));
    }
    r.unwrap_or_else(|e| panic!("migrate: {e}"));
    check("L626", &enabled);
}

#[tokio::test]
async fn migration__compatibility__test_change_table_allows_if_exists_option_on_7_0() {
    let mut m = setup().await;
    // `t.remove :foo, if_exists: true`: the condition is the caller's in a `change_table` block.
    m.apply(|s| {
        s.compat(Compat::V7_0);
        s.change_table("testings", |t| {
            if t.column_exists("foo") {
                t.remove("foo");
            }
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    check(
        "L348",
        &m.catalog().column("testings", "foo").await.is_some(),
    );
}

#[tokio::test]
async fn migration__compatibility__test_add_reference_allows_if_exists_option_on_7_0() {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V7_0);
        s.add_reference("testings", "widget_id", "widgets")
            .null()
            .if_not_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("add_reference: {e}"));
    check(
        "L360",
        &m.catalog().column("testings", "widget_id").await.is_some(),
    );
}

// ---- comments reverted on `Migration[5.2]` (D229, PostgreSQL) ----------------------------

#[tokio::test]
async fn migration__compatibility__test_change_column_comment_can_be_reverted() {
    if rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Postgres, "legacy-comment-revert") {
        return;
    }
    let mut m = setup().await;
    // `revert { change_column_comment(:testings, :foo, "comment") }`: `Migration[5.2]` runs the
    // reverted call as it is.
    m.apply(|s| {
        s.compat(Compat::V5_2);
        s.revert(|s| s.change_column_comment("testings", "foo", None, Some("comment")));
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let comment = db_column(&m, "testings", "foo").await.comment;
    check("L241", &(comment.as_deref() == Some("comment")));
}

#[tokio::test]
async fn migration__compatibility__test_change_table_comment_can_be_reverted() {
    if rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Postgres, "legacy-comment-revert") {
        return;
    }
    let mut m = setup().await;
    // `revert { change_table_comment(:testings, "comment") }`, as for the column comment.
    m.apply(|s| {
        s.compat(Compat::V5_2);
        s.revert(|s| s.change_table_comment("testings", None, Some("comment")));
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let comment = m
        .db()
        .schema()
        .table("testings")
        .await
        .unwrap_or_else(|e| panic!("table: {e}"))
        .and_then(|t| t.comment);
    check("L255", &comment);
}

// ---- `Migration[4.2]` (D3104): `compat(Compat::V4_2)` -----------------------------------------
//
// Rails' `Migration[x.y]` is a class; loco-orm's migration declares it with `Change::compat`, and a
// recording with `s.compat(..)`. The level applies to what is recorded after it.
use loco_orm::migrate::Compat;

/// `column_exists?(table, name, null: expected)`.
async fn null_is(m: &mut Mig, table: &str, name: &str, expected: bool) -> bool {
    m.catalog()
        .column(table, name)
        .await
        .is_some_and(|c| c.null == expected)
}

#[tokio::test]
async fn migration__compatibility__test_migration_doesnt_remove_named_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo").name("custom_index_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let named = |ix: &[loco_orm_conformance::catalog::Index]| {
        ix.iter()
            .any(|i| i.name == "custom_index_name" && i.columns == ["foo"])
    };
    let before = m.catalog().indexes("testings").await;
    check("L47", &named(&before));
    // `remove_index :testings, :foo` by the default name `index_testings_on_foo`: no such index.
    let r = m
        .apply(|s| {
            s.compat(Compat::V4_2);
            s.remove_index("testings", "foo");
        })
        .await;
    check_err("L48", &r);
    let after = m.catalog().indexes("testings").await;
    check("L49", &named(&after));
}

#[tokio::test]
async fn migration__compatibility__test_migration_does_remove_unnamed_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "bar");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check("L62", &m.catalog().index_exists("testings", &["bar"]).await);
    m.apply(|s| {
        s.compat(Compat::V4_2);
        s.remove_index("testings", "bar");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    check("L64", &m.catalog().index_exists("testings", &["bar"]).await);
}

#[tokio::test]
async fn migration__compatibility__test_references_does_not_add_index_by_default() {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V4_2);
        s.create_table("more_testings", |t| {
            t.id();
            t.references("foo_id", "foos");
            t.references("bar_id", "bars").index(false);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check(
        "L79",
        &m.catalog().index_exists("more_testings", &["foo_id"]).await,
    );
    check(
        "L80",
        &m.catalog().index_exists("more_testings", &["bar_id"]).await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_timestamps_have_null_constraints_if_not_present_in_migration_of_create_table(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V4_2);
        s.create_table("more_testings", |t| {
            t.id();
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check(
        "L96",
        &null_is(&mut m, "more_testings", "created_at", true).await,
    );
    check(
        "L97",
        &null_is(&mut m, "more_testings", "updated_at", true).await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_timestamps_have_null_constraints_if_not_present_in_migration_of_change_table(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V4_2);
        s.change_table("testings", |t| {
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    check(
        "L113",
        &null_is(&mut m, "testings", "created_at", true).await,
    );
    check(
        "L114",
        &null_is(&mut m, "testings", "updated_at", true).await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_timestamps_have_null_constraints_if_not_present_in_migration_of_change_table_with_bulk(
) {
    // Rails guards the test with `supports_bulk_alter?`: PostgreSQL only.
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V4_2);
        s.change_table_bulk("testings", |t| {
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table_bulk: {e}"));
    check(
        "L129",
        &null_is(&mut m, "testings", "created_at", true).await,
    );
    check(
        "L130",
        &null_is(&mut m, "testings", "updated_at", true).await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_timestamps_have_null_constraints_if_not_present_in_migration_for_adding_timestamps_to_existing_table(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V4_2);
        s.add_timestamps("testings");
    })
    .await
    .unwrap_or_else(|e| panic!("add_timestamps: {e}"));
    check(
        "L143",
        &null_is(&mut m, "testings", "created_at", true).await,
    );
    check(
        "L144",
        &null_is(&mut m, "testings", "updated_at", true).await,
    );
}

// ---- `Migration[5.2]` and older: no precision (D3104) -----------------------------------------

/// `column_exists?(table, name, null: false, precision: nil)`: declared with no `(n)`.
async fn implicit_precision(m: &mut Mig, table: &str, name: &str, null: bool) -> bool {
    let Some(ty) = declared_type(m, table, name).await else {
        return false;
    };
    !ty.contains('(') && null_is(m, table, name, null).await
}

#[tokio::test]
async fn migration__compatibility__test_timestamps_doesnt_set_precision_on_create_table() {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V5_2);
        s.create_table("more_testings", |t| {
            t.id();
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check(
        "L158",
        &implicit_precision(&mut m, "more_testings", "created_at", false).await,
    );
    check(
        "L159",
        &implicit_precision(&mut m, "more_testings", "updated_at", false).await,
    );
}

/// `Time.now`.
fn time_now(m: &Mig) -> loco_orm::NaiveDateTime {
    m.db().now().naive_utc()
}

#[tokio::test]
async fn migration__compatibility__test_timestamps_doesnt_set_precision_on_change_table() {
    let mut m = setup().await;
    let now = time_now(&m);
    // `t.timestamps default: Time.now`: `timestamps()` takes no default, so the block sets it.
    m.apply(move |s| {
        s.compat(Compat::V5_2);
        s.change_table("testings", |t| {
            t.timestamps();
            t.change_default_to("created_at", now);
            t.change_default_to("updated_at", now);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    check(
        "L175",
        &implicit_precision(&mut m, "testings", "created_at", false).await,
    );
    check(
        "L176",
        &implicit_precision(&mut m, "testings", "updated_at", false).await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_timestamps_doesnt_set_precision_on_change_table_with_bulk()
{
    // Rails guards the test with `supports_bulk_alter?`: PostgreSQL only.
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V5_2);
        s.change_table_bulk("testings", |t| {
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table_bulk: {e}"));
    check(
        "L191",
        &implicit_precision(&mut m, "testings", "created_at", false).await,
    );
    check(
        "L192",
        &implicit_precision(&mut m, "testings", "updated_at", false).await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_timestamps_doesnt_set_precision_on_add_timestamps() {
    let mut m = setup().await;
    let now = time_now(&m);
    m.apply(move |s| {
        s.compat(Compat::V5_2);
        s.add_timestamps_with("testings", |c| {
            c.default(now);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_timestamps: {e}"));
    check(
        "L205",
        &implicit_precision(&mut m, "testings", "created_at", false).await,
    );
    check(
        "L206",
        &implicit_precision(&mut m, "testings", "updated_at", false).await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_create_table_allows_duplicate_column_names() {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V5_2);
        s.create_table("tests", |t| {
            t.id();
            t.integer("some_id").null();
            t.string("some_id").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let column = db_column(&m, "tests", "some_id").await;
    check("L272", &Sym::new(&column.rails_type()));
}

/// `Testing`.
#[model(table_name = "testings")]
struct Testing {
    id: Id<Testing>,
    foo: Option<String>,
    bar: Option<String>,
}

#[tokio::test]
async fn migration__compatibility__test_legacy_change_column_with_null_executes_update() {
    // Rails runs the test inside `if current_adapter?(:PostgreSQLAdapter)`.
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    Testing::new()
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Testing.create!: {e}"));
    m.apply(|s| {
        s.compat(Compat::V5_1);
        s.change_column("testings", "foo", |c| {
            c.string().limit(10).default("foobar").not_null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let foos: Vec<Option<String>> = Testing::all()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Testing.all: {e}"))
        .into_iter()
        .map(|t| t.foo)
        .collect();
    check("L290", &foos);
}

/// `add_column :testings, :published_at, :datetime, default: Time.now` at `level`.
async fn add_published_at(m: &mut Mig, level: Compat) {
    let now = time_now(m);
    m.apply(move |s| {
        s.compat(level);
        s.add_column("testings", "published_at", |c| {
            c.datetime().null().default(now);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
}

#[tokio::test]
async fn migration__compatibility__test_datetime_doesnt_set_precision_on_add_column_5_0() {
    let mut m = setup().await;
    add_published_at(&mut m, Compat::V5_0).await;
    check(
        "L322",
        &implicit_precision(&mut m, "testings", "published_at", true).await,
    );
}

#[tokio::test]
async fn migration__compatibility__test_datetime_doesnt_set_precision_on_add_column_6_1() {
    let mut m = setup().await;
    add_published_at(&mut m, Compat::V6_1).await;
    check(
        "L334",
        &implicit_precision(&mut m, "testings", "published_at", true).await,
    );
}

/// The levels `DefaultPrecisionImplicitTestCases` is included in: 4.2 to 6.1.
const IMPLICIT: [Compat; 6] = [
    Compat::V4_2,
    Compat::V5_0,
    Compat::V5_1,
    Compat::V5_2,
    Compat::V6_0,
    Compat::V6_1,
];

#[tokio::test]
async fn migration__compatibility__test_datetime_doesnt_set_precision_on_create_table() {
    let mut m = setup().await;
    let mut all = true;
    for (at, level) in IMPLICIT.into_iter().enumerate() {
        let table = format!("more_testings_{at}");
        let name = table.clone();
        m.apply(move |s| {
            s.compat(level);
            s.create_table(&name, |t| {
                t.id();
                t.datetime("published_at").null();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
        all &= implicit_precision(&mut m, &table, "published_at", true).await;
    }
    check("L821", &all);
}

#[tokio::test]
async fn migration__compatibility__test_datetime_doesnt_set_precision_on_change_table() {
    let mut m = setup().await;
    let now = time_now(&m);
    let mut all = true;
    for (at, level) in IMPLICIT.into_iter().enumerate() {
        let table = format!("more_testings_{at}");
        let (name, again) = (table.clone(), table.clone());
        m.apply(move |s| {
            s.compat(level);
            s.create_table(&name, |t| {
                t.id();
                t.datetime("published_at").null();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
        m.apply(move |s| {
            s.compat(level);
            s.change_table(&again, |t| {
                t.change("published_at", |c| {
                    c.datetime().default(now);
                });
            });
        })
        .await
        .unwrap_or_else(|e| panic!("change_table: {e}"));
        all &= implicit_precision(&mut m, &table, "published_at", true).await;
    }
    check("L805", &all);
}

#[tokio::test]
async fn migration__compatibility__test_datetime_doesnt_set_precision_on_change_column() {
    let mut m = setup().await;
    let mut all = true;
    for (at, level) in IMPLICIT.into_iter().enumerate() {
        let table = format!("more_testings_{at}");
        let (name, again) = (table.clone(), table.clone());
        m.apply(move |s| {
            s.compat(level);
            s.create_table(&name, |t| {
                t.id();
                t.date("published_at").null();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
        m.apply(move |s| {
            s.compat(level);
            s.change_column(&again, "published_at", |c| {
                c.datetime().null();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("change_column: {e}"));
        all &= implicit_precision(&mut m, &table, "published_at", true).await;
    }
    check("L843", &all);
}

// ---- `Migration[5.0]` and older: integer keys (D3104) -----------------------------------------
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{
    check_held, check_holds, check_match, rails_skipped, use_class,
};

/// The table's text in the dump (the Rust schema DSL).
async fn dump_of(m: &Mig, table: &str) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&[table]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

/// The classes of `LegacyPrimaryKeyTest` and the level of each.
const LEGACY_KEYS: [(Compat, &str); 2] = [(Compat::V5_0, "V5_0"), (Compat::V4_2, "V4_2")];

/// `LegacyPrimaryKey`.
#[model(table_name = "legacy_primary_keys")]
struct LegacyPrimaryKey {
    id: Id<LegacyPrimaryKey>,
}

/// `LegacyPrimaryKey.create!`.
async fn create_legacy(m: &Mig) -> loco_orm::Result<LegacyPrimaryKey> {
    LegacyPrimaryKey::new().create().on(m.db()).await
}

/// `assert_legacy_primary_key` (`compatibility_test.rb:1320`): the key is the `id` column, an
/// integer, not a bigint; PostgreSQL's dump spells it `serial`.
async fn assert_legacy_primary_key(m: &Mig) {
    let keys = m
        .db()
        .schema()
        .primary_key("legacy_primary_keys")
        .await
        .unwrap_or_else(|e| panic!("primary_key: {e}"));
    check("L1321", &keys.first());
    let key = db_column(m, "legacy_primary_keys", "id").await;
    check("L1325", &Sym::new(&key.rails_type()));
    check("L1326", &(key.ty != DbColumnType::BigInt));
    check("L1327", &key.null);
    if m.dialect() == loco_orm_conformance::oracle::Dialect::Postgres {
        let dump = dump_of(m, "legacy_primary_keys").await;
        check_match(
            "L1331",
            &dump,
            r#"s\.create_table\("legacy_primary_keys", \|t\| \{[^}]*t\.serial\("id"\)\.primary_key\(\)"#,
        );
    }
}

#[tokio::test]
async fn migration__compatibility__test_legacy_primary_key_should_be_auto_incremented() {
    let mut m = Mig::new().await;
    for (level, class) in LEGACY_KEYS {
        use_class(class);
        m.apply(move |s| {
            s.compat(level);
            s.create_table("legacy_primary_keys", |t| {
                t.id();
                t.references("legacy_ref_id", "legacy_refs").null();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
        assert_legacy_primary_key(&m).await;
        let legacy_ref = db_column(&m, "legacy_primary_keys", "legacy_ref_id").await;
        check("L1174", &(legacy_ref.ty != DbColumnType::BigInt));
        let record1 = create_legacy(&m)
            .await
            .unwrap_or_else(|e| panic!("LegacyPrimaryKey.create!: {e}"));
        let first = record1.id.into_inner();
        check("L1177", &first);
        record1
            .delete()
            .on(m.db())
            .await
            .unwrap_or_else(|e| panic!("record1.destroy: {e}"));
        let record2 = create_legacy(&m)
            .await
            .unwrap_or_else(|e| panic!("LegacyPrimaryKey.create!: {e}"));
        let second = record2.id.into_inner();
        check("L1182", &second);
        check_held("L1183", &["assert_operator"], second > first);
        drop_again(&mut m, "legacy_primary_keys").await;
    }
}

#[tokio::test]
async fn migration__compatibility__test_legacy_integer_primary_key_should_not_be_auto_incremented()
{
    // Rails skips it on SQLite (`skip if current_adapter?(:SQLite3Adapter)`).
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    for (level, class) in LEGACY_KEYS {
        use_class(class);
        // `create_table :legacy_primary_keys, id: :integer`: an integer key with no sequence.
        m.apply(move |s| {
            s.compat(level);
            s.create_table("legacy_primary_keys", |t| {
                t.integer("id").primary_key();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
        check_err("L1198", &create_legacy(&m).await);
        let dump = dump_of(&m, "legacy_primary_keys").await;
        check_match(
            "L1203",
            &dump,
            r#"s\.create_table\("legacy_primary_keys", \|t\| \{\n\s+t\.integer\("id"\)\.primary_key\(\)"#,
        );
        drop_again(&mut m, "legacy_primary_keys").await;
    }
}

#[tokio::test]
async fn migration__compatibility__test_legacy_primary_key_in_create_table_should_be_integer() {
    let mut m = Mig::new().await;
    for (level, class) in LEGACY_KEYS {
        use_class(class);
        // `create_table :legacy_primary_keys, id: false { t.primary_key :id }`.
        m.apply(move |s| {
            s.compat(level);
            s.create_table("legacy_primary_keys", |t| {
                t.id();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
        assert_legacy_primary_key(&m).await;
        drop_again(&mut m, "legacy_primary_keys").await;
    }
}

#[tokio::test]
async fn migration__compatibility__test_legacy_join_table_foreign_keys_should_be_integer() {
    let mut m = Mig::new().await;
    for (level, class) in LEGACY_KEYS {
        use_class(class);
        m.apply(move |s| {
            s.compat(level);
            s.create_join_table("apples", "bananas", |_| {});
        })
        .await
        .unwrap_or_else(|e| panic!("create_join_table: {e}"));
        // `null: false` is a column without `.null()` in the dump.
        let dump = dump_of(&m, "apples_bananas").await;
        check_match("L1263", &dump, r#"t\.integer\("apple_id"\);"#);
        check_match("L1264", &dump, r#"t\.integer\("banana_id"\);"#);
        drop_again(&mut m, "apples_bananas").await;
    }
}

#[tokio::test]
async fn migration__compatibility__test_legacy_join_table_column_options_should_be_overwritten() {
    let mut m = Mig::new().await;
    for (level, class) in LEGACY_KEYS {
        use_class(class);
        m.apply(move |s| {
            s.compat(level);
            s.join_table("apples", "bananas")
                .columns(|c| {
                    c.bigint();
                })
                .create(|_| {});
        })
        .await
        .unwrap_or_else(|e| panic!("create_join_table: {e}"));
        let dump = dump_of(&m, "apples_bananas").await;
        check_match("L1278", &dump, r#"t\.bigint\("apple_id"\);"#);
        check_match("L1279", &dump, r#"t\.bigint\("banana_id"\);"#);
        drop_again(&mut m, "apples_bananas").await;
    }
}

/// The levels `LegacyPolymorphicReferenceIndexTestCases` is included in, with the class of each.
const POLYMORPHIC: [(Compat, &str); 5] = [
    (Compat::V6_0, "V6_0"),
    (Compat::V5_2, "V5_2"),
    (Compat::V5_1, "V5_1"),
    (Compat::V5_0, "V5_0"),
    (Compat::V4_2, "V4_2"),
];

/// `index_exists?(table, [:<name>_type, :<name>_id], name: :index_<table>_on_<name>_type_and_<name>_id)`.
async fn polymorphic_index(m: &Mig, table: &str, name: &str) -> bool {
    let columns = [format!("{name}_type"), format!("{name}_id")];
    let index = format!("index_{table}_on_{name}_type_and_{name}_id");
    m.db()
        .schema()
        .index_named(table, &index)
        .await
        .unwrap_or_else(|e| panic!("indexes: {e}"))
        .is_some_and(|i| i.columns == columns)
}

/// Drop `table` again: the next class starts without it (Rails' `ensure` and `teardown`).
async fn drop_again(m: &mut Mig, table: &'static str) {
    m.apply(move |s| s.drop_table(table))
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
}

#[tokio::test]
async fn migration__compatibility__test_create_table_with_polymorphic_reference_uses_all_column_names_in_index(
) {
    if known_gap(OracleDialect::Sqlite, "legacy-morph-index-name") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "legacy-morph-index-name") {
        return;
    }
    let mut m = Mig::new().await;
    for (level, class) in POLYMORPHIC {
        use_class(class);
        m.apply(move |s| {
            s.compat(level);
            s.create_table("more_testings", |t| {
                t.id();
                t.morph("widget").null().index(true);
                t.morph("gizmo").null().index(true);
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
        check(
            "L1043",
            &polymorphic_index(&m, "more_testings", "widget").await,
        );
        check(
            "L1044",
            &polymorphic_index(&m, "more_testings", "gizmo").await,
        );
        drop_again(&mut m, "more_testings").await;
    }
}

#[tokio::test]
async fn migration__compatibility__test_legacy_primary_key_in_change_table_should_be_integer() {
    let mut m = Mig::new().await;
    for (level, class) in LEGACY_KEYS {
        use_class(class);
        m.apply(move |s| {
            s.compat(level);
            s.create_table("legacy_primary_keys", |t| {
                t.integer("dummy").null();
            });
            // `change_table { |t| t.primary_key :id }`.
            s.change_table("legacy_primary_keys", |t| {
                t.id();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("change_table: {e}"));
        assert_legacy_primary_key(&m).await;
        drop_again(&mut m, "legacy_primary_keys").await;
    }
}

#[tokio::test]
async fn migration__compatibility__test_add_column_with_legacy_primary_key_should_be_integer() {
    let mut m = Mig::new().await;
    for (level, class) in LEGACY_KEYS {
        use_class(class);
        m.apply(move |s| {
            s.compat(level);
            s.create_table("legacy_primary_keys", |t| {
                t.integer("dummy").null();
            });
            // `add_column :legacy_primary_keys, :id, :primary_key` is `bigserial` in current
            // Rails, which `Migration[5.0]` makes `serial`.
            s.add_column("legacy_primary_keys", "id", |c| {
                c.bigserial().primary_key();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("add_column: {e}"));
        assert_legacy_primary_key(&m).await;
        drop_again(&mut m, "legacy_primary_keys").await;
    }
}

// ---- `Migration[6.0]` and `Migration[7.0]` (D3104) ---------------------------------------------
use loco_orm::migrate::identifier_limit;

/// The identifier limit of the database under test (`connection.table_name_length`).
fn name_limit(m: &Mig) -> usize {
    identifier_limit(
        if m.dialect() == loco_orm_conformance::oracle::Dialect::Sqlite {
            loco_orm::Dialect::Sqlite
        } else {
            loco_orm::Dialect::Postgres
        },
    )
}

/// The text of an error, `""` for success.
fn message<T>(r: &loco_orm::Result<T>) -> String {
    r.as_ref()
        .err()
        .map_or_else(String::new, ToString::to_string)
}

/// `column.sql_type` matches /integer/i on SQLite and `column.bigint?` elsewhere.
async fn integer_or_bigint(m: &mut Mig, table: &str, column: &str, sqlite_key: &str, pg_key: &str) {
    let ty = m
        .catalog()
        .column(table, column)
        .await
        .map_or_else(String::new, |c| c.sql_type);
    if m.dialect() == loco_orm_conformance::oracle::Dialect::Sqlite {
        check_match(sqlite_key, &ty, "(?i)integer");
    } else {
        let lower = ty.to_lowercase();
        check_held(
            pg_key,
            &["assert_predicate"],
            lower.contains("bigint") || lower.contains("int8"),
        );
    }
}

#[tokio::test]
async fn migration__compatibility__test_references_on_create_table_on_6_0() {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V6_0);
        s.create_table("more_testings", |t| {
            t.id();
            t.references("testings_id", "testings");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    integer_or_bigint(&mut m, "more_testings", "testings_id", "L377", "L379").await;
}

#[tokio::test]
async fn migration__compatibility__test_add_reference_on_6_0() {
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V6_0);
        s.create_table("more_testings", |t| {
            t.id();
            t.string("test").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.compat(Compat::V6_0);
        s.add_reference("more_testings", "testings_id", "testings");
    })
    .await
    .unwrap_or_else(|e| panic!("add_reference: {e}"));
    integer_or_bigint(&mut m, "more_testings", "testings_id", "L481", "L483").await;
}

#[tokio::test]
async fn migration__compatibility__test_add_index_errors_on_too_long_name_7_0() {
    let mut m = setup().await;
    let r = m
        .apply(|s| {
            s.compat(Compat::V7_0);
            s.add_column("testings", "very_long_column_name_to_test_with", |c| {
                c.string().null();
            });
            s.add_index(
                "testings",
                ["foo", "bar", "very_long_column_name_to_test_with"],
            );
        })
        .await;
    check_err("L393", &r);
    let text = message(&r);
    check_match(
        "L397",
        &text,
        "(?i)index_testings_on_foo_and_bar_and_very_long_column_name_to_test_with",
    );
    check_match("L398", &text, "(?i)is too long");
}

#[tokio::test]
async fn migration__compatibility__test_create_table_add_index_errors_on_too_long_name_7_0() {
    let mut m = setup().await;
    let r = m
        .apply(|s| {
            s.compat(Compat::V7_0);
            s.create_table("more_testings", |t| {
                t.id();
                t.integer("foo").null();
                t.integer("bar").null();
                t.integer("very_long_column_name_to_test_with").null();
                t.index(["foo", "bar", "very_long_column_name_to_test_with"]);
            });
        })
        .await;
    check_err("L413", &r);
    let text = message(&r);
    check_match(
        "L417",
        &text,
        "(?i)index_more_testings_on_foo_and_bar_and_very_long_column_name_to_test_with",
    );
    check_match("L418", &text, "(?i)is too long");
}

#[tokio::test]
async fn migration__compatibility__test_rename_table_errors_on_too_long_index_name_7_0() {
    let mut m = setup().await;
    let long = "a".repeat(name_limit(&m));
    let name = long.clone();
    let r = m
        .apply(move |s| {
            s.compat(Compat::V7_0);
            s.add_index("testings", "foo");
            s.rename_table("testings", &name);
        })
        .await;
    check_err("L434", &r);
    let text = message(&r);
    check_match("L438", &text, &format!("(?i)index_{long}_on_foo"));
    check_match("L439", &text, "(?i)is too long");
}

#[tokio::test]
async fn migration__compatibility__test_create_table_on_7_0() {
    let mut m = setup().await;
    let long = "a".repeat(name_limit(&m) + 1);
    // A run that failed leaves the table behind (Rails drops it in `ensure`).
    drop(m.execute(&format!("DROP TABLE IF EXISTS \"{long}\"")).await);
    let name = long.clone();
    m.apply(move |s| {
        s.compat(Compat::V7_0);
        s.create_table(&name, |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L511", &m.catalog().table_exists(&long).await);
    // Rails' `ensure connection.drop_table(long_table_name)`.
    drop(m.execute(&format!("DROP TABLE IF EXISTS \"{long}\"")).await);
}

#[tokio::test]
async fn migration__compatibility__test_rename_table_on_7_0() {
    let mut m = setup().await;
    let long = "b".repeat(name_limit(&m) + 1);
    // A run that failed leaves the table behind (Rails drops it in `ensure`).
    drop(m.execute(&format!("DROP TABLE IF EXISTS \"{long}\"")).await);
    m.apply(|s| {
        s.create_table("more_testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let name = long.clone();
    m.apply(move |s| {
        s.compat(Compat::V7_0);
        s.rename_table("more_testings", &name);
    })
    .await
    .unwrap_or_else(|e| panic!("rename_table: {e}"));
    check("L541", &m.catalog().table_exists(&long).await);
    check("L542", &m.catalog().table_exists("more_testings").await);
    check("L543", &m.catalog().table_exists(&long).await);
    drop(m.execute(&format!("DROP TABLE IF EXISTS \"{long}\"")).await);
}

#[tokio::test]
async fn migration__compatibility__test_change_column_null_with_non_boolean_arguments_does_not_raise_in_old_rails_versions(
) {
    let mut m = setup().await;
    // `change_column_null :testings, :name, from: true, to: false`: `Migration[7.0]` reads the
    // hash as true. `change_column_null` takes a `bool`, so the port gives the value it reads.
    let r = m
        .apply(|s| {
            s.compat(Compat::V7_0);
            s.add_column("testings", "name", |c| {
                c.string().null();
            });
            s.change_column_null("testings", "name", true);
        })
        .await;
    check_holds("L591", r.is_ok());
    let before = NamedTesting::count().on(m.db()).await.unwrap();
    create_unnamed(&m)
        .await
        .unwrap_or_else(|e| panic!("TestModel.create!: {e}"));
    let after = NamedTesting::count().on(m.db()).await.unwrap();
    check("L594", &(after - before));
}

#[tokio::test]
async fn migration__compatibility__test_remove_foreign_key_on_7_0() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("sub_testings", |t| {
            t.id();
            t.references("testing_id", "testings").foreign_key(true);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.compat(Compat::V7_0);
        s.remove_foreign_key("sub_testings", "testings")
            .column("testing_id");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    let keys = crate::catx::foreign_keys(&mut m, "sub_testings").await;
    check("L735", &keys.len());
}

#[tokio::test]
async fn migration__compatibility__test_legacy_add_foreign_key_with_deferrable_true() {
    // Rails runs the test under `if current_adapter?(:PostgreSQLAdapter)`.
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.compat(Compat::V7_0);
        s.create_table("sub_testings", |t| {
            t.bigint("testing_id").null();
        });
        s.add_foreign_key("sub_testings", "testings")
            .column("testing_id")
            .name("deferrable_foreign_key")
            .deferrable();
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let keys = crate::catx::foreign_keys(&mut m, "sub_testings").await;
    check("L645", &keys.len());
    check(
        "L646",
        &Sym::new(
            keys.first()
                .and_then(|k| k.deferrable.as_deref())
                .unwrap_or("none"),
        ),
    );
}

#[tokio::test]
async fn migration__compatibility__test_remove_foreign_key_on_8_0() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("sub_testings", |t| {
            t.id();
            t.references("testing_id", "testings").foreign_key(true);
            t.references("experiment_id", "testings").foreign_key(true);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    // `change_table { t.remove_foreign_key :testings; t.remove_foreign_key :testings, column: :experiment_id }`.
    let r = m
        .apply(|s| {
            s.compat(Compat::V8_0);
            s.change_table("sub_testings", |t| {
                t.remove_foreign_key("testings");
                t.remove_foreign_key("testings").column("experiment_id");
            });
        })
        .await;
    check_err("L706", &r);
    let keys = crate::catx::foreign_keys(&mut m, "sub_testings").await;
    check("L712", &keys.len());
}

#[tokio::test]
async fn migration__compatibility__test_legacy_bigint_primary_key_should_not_be_auto_incremented() {
    let mut m = Mig::new().await;
    for (level, class) in LEGACY_KEYS {
        use_class(class);
        // `create_table :legacy_primary_keys, id: :bigint do |t| end`: no default.
        m.apply(move |s| {
            s.compat(level);
            s.create_table("legacy_primary_keys", |t| {
                t.bigint("id").primary_key();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
        check_err("L1310", &create_legacy(&m).await);
        let dump = dump_of(&m, "legacy_primary_keys").await;
        check_match(
            "L1315",
            &dump,
            r#"s\.create_table\("legacy_primary_keys", \|t\| \{\n\s+t\.bigint\("id"\)\.primary_key\(\)"#,
        );
        drop_again(&mut m, "legacy_primary_keys").await;
    }
}

#[tokio::test]
async fn migration__compatibility__test_legacy_migrations_not_raise_exception_on_reverting_transaction(
) {
    let mut m = Mig::new().await;
    // The runner takes down only what it took up.
    m.apply(|s| {
        s.compat(Compat::V5_2);
        s.transaction(|s| s.execute("select 1"));
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check_holds("L225", m.revert_last().await.is_ok());
}
