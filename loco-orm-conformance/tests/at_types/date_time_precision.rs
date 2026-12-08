//! `date_time_precision_test.rb`.
//!
//! `@connection.create_table(:foos)` + `add_column` is two migration steps on a scratch
//! database (`Mig`); `Foo.columns_hash[..]` is the reflected column (`db.schema().column`),
//! so `precision` and `limit` are what the database reports, not what the test declared.
//! The schema dump (`dump_table_schema`) is loco-orm's migration source: Rails' `t.datetime
//! "x", precision: nil, null: false` is `t.timestamp("x").precision(None);`, and the
//! absence of `.null()` is `null: false` (`check_match`, D129).
//! The assignment-truncation and formatting rows need a per-column precision cast on
//! the model field and the builder's range check (GAPS-AT-types).
use loco_orm::migrate::DumpOptions;
use loco_orm::reflect::Reflect;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// `create_table(:foos, force: true)`: a table with its key only.
async fn empty_foos() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m
}

/// `Foo.columns_hash[name]`.
async fn column(m: &Mig, name: &str) -> loco_orm::migrate::reflect::DbColumn {
    m.db()
        .schema()
        .column("foos", name)
        .await
        .unwrap_or_else(|e| panic!("reflect: {e}"))
        .unwrap_or_else(|| panic!("no column {name}"))
}

/// `dump_table_schema("foos")`.
async fn dump_foos(m: &Mig) -> String {
    m.db()
        .dump_schema(&DumpOptions::new().only(&["foos"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn date_time_precision__test_datetime_data_type_with_precision() {
    let mut m = empty_foos().await;
    m.apply(|s| {
        s.add_column("foos", "created_at", |c| {
            c.datetime().null().precision(0);
        });
        s.add_column("foos", "updated_at", |c| {
            c.datetime().null().precision(5);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    check("L27", &column(&m, "created_at").await.precision);
    check("L28", &column(&m, "updated_at").await.precision);
}

#[tokio::test]
async fn date_time_precision__test_timestamps_helper_with_custom_precision() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
            t.timestamps().precision(4);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L73", &column(&m, "created_at").await.precision);
    check("L74", &column(&m, "updated_at").await.precision);
}

#[tokio::test]
async fn date_time_precision__test_passing_precision_to_datetime_does_not_set_limit() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
            t.timestamps().precision(4);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L81", &column(&m, "created_at").await.limit);
    check("L82", &column(&m, "updated_at").await.limit);
}

#[tokio::test]
async fn date_time_precision__test_schema_dump_with_default_precision_is_not_dumped() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
            t.timestamps().precision(6);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let out = dump_foos(&m).await;
    check_match("L235", &out, r#"t\.timestamp\("created_at"\);"#);
    check_match("L236", &out, r#"t\.timestamp\("updated_at"\);"#);
}

#[tokio::test]
async fn date_time_precision__test_schema_dump_with_without_precision_has_precision_as_nil() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
            t.timestamps().precision(None);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let out = dump_foos(&m).await;
    check_match("L244", &out, r#"t\.timestamp\("created_at"\)\.precision\(None\);"#);
    check_match("L245", &out, r#"t\.timestamp\("updated_at"\)\.precision\(None\);"#);
}

#[tokio::test]
async fn date_time_precision__test_datetime_precision_with_zero_should_be_dumped() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
            t.timestamps().precision(0);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let out = dump_foos(&m).await;
    check_match("L254", &out, r#"t\.timestamp\("created_at"\)\.precision\(0\);"#);
    check_match("L255", &out, r#"t\.timestamp\("updated_at"\)\.precision\(0\);"#);
}

// ---- known gaps ---------------------------------------------------------------------------

#[tokio::test]
async fn date_time_precision__test_datetime_precision_is_truncated_on_assignment() {
    if gap("column-precision-cast") {
        return;
    }
    unreachable!("known gap: column-precision-cast");
}

#[tokio::test]
async fn date_time_precision__test_no_datetime_precision_isnt_truncated_on_assignment() {
    if gap("column-precision-cast") {
        return;
    }
    unreachable!("known gap: column-precision-cast");
}

#[tokio::test]
async fn date_time_precision__test_invalid_datetime_precision_raises_error() {
    if gap("precision-range-check") {
        return;
    }
    unreachable!("known gap: precision-range-check");
}

#[tokio::test]
async fn date_time_precision__test_formatting_datetime_according_to_precision() {
    if gap("column-precision-cast") {
        return;
    }
    unreachable!("known gap: column-precision-cast");
}

#[tokio::test]
async fn date_time_precision__test_formatting_datetime_according_to_precision_using_timestamptz() {
    if rails_skipped() {
        return;
    }
    if gap("column-precision-cast") {
        return;
    }
    unreachable!("known gap: column-precision-cast");
}
