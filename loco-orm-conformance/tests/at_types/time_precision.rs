//! `time_precision_test.rb`. Same shape as `date_time_precision`: a scratch table, the
//! reflected column, the migration-source dump. The assignment-truncation, formatting and
//! range rows are known gaps (research/orm-eval/state/GAPS-PP.md).
use loco_orm::migrate::DumpOptions;
use loco_orm::reflect::Reflect;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// `create_table(:foos, force: true) { |t| t.time :start, precision: a; t.time :finish, ... }`.
async fn foos(start: Option<u32>, finish: Option<u32>) -> Mig {
    let mut m = Mig::new().await;
    m.apply(move |s| {
        s.create_table("foos", |t| {
            t.id();
            t.time("start").null().precision(start);
            t.time("finish").null().precision(finish);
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
async fn time_precision__test_time_data_type_with_precision() {
    // `create_table` then `add_column :start, :time, precision: 3` / `:finish, precision: 6`.
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.add_column("foos", "start", |c| {
            c.time().null().precision(3);
        });
        s.add_column("foos", "finish", |c| {
            c.time().null().precision(6);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    check("L26", &column(&m, "start").await.precision);
    check("L27", &column(&m, "finish").await.precision);
}

#[tokio::test]
async fn time_precision__test_passing_precision_to_time_does_not_set_limit() {
    let m = foos(Some(3), Some(6)).await;
    check("L73", &column(&m, "start").await.limit);
    check("L74", &column(&m, "finish").await.limit);
}

#[tokio::test]
async fn time_precision__test_schema_dump_includes_time_precision() {
    let m = foos(Some(4), Some(6)).await;
    let out = dump_foos(&m).await;
    check_match(
        "L109",
        &out,
        r#"t\.time\("start"\)\.precision\(4\)\.null\(\);"#,
    );
    check_match(
        "L110",
        &out,
        r#"t\.time\("finish"\)\.precision\(6\)\.null\(\);"#,
    );
}

#[tokio::test]
async fn time_precision__test_time_precision_with_zero_should_be_dumped() {
    if rails_skipped() {
        return;
    }
    let m = foos(Some(0), Some(0)).await;
    let out = dump_foos(&m).await;
    check_match(
        "L120",
        &out,
        r#"t\.time\("start"\)\.precision\(0\)\.null\(\);"#,
    );
    check_match(
        "L121",
        &out,
        r#"t\.time\("finish"\)\.precision\(0\)\.null\(\);"#,
    );
}

// ---- known gaps ---------------------------------------------------------------------------

#[tokio::test]
async fn time_precision__test_time_precision_is_truncated_on_assignment() {
    if gap("column-precision-cast") {
        return;
    }
    unreachable!("known gap: column-precision-cast");
}

#[tokio::test]
async fn time_precision__test_no_time_precision_isnt_truncated_on_assignment() {
    if gap("column-precision-cast") {
        return;
    }
    unreachable!("known gap: column-precision-cast");
}

#[tokio::test]
async fn time_precision__test_invalid_time_precision_raises_error() {
    if gap("precision-range-check") {
        return;
    }
    unreachable!("known gap: precision-range-check");
}

#[tokio::test]
async fn time_precision__test_formatting_time_according_to_precision() {
    if gap("column-precision-cast") {
        return;
    }
    unreachable!("known gap: column-precision-cast");
}
