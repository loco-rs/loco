//! `adapters/postgresql/change_schema_test.rb` (`change-table`): `change_column` of a string
//! column to a timestamp type, with `using:` or `cast_as:`. Rails' `:timestamp` is a timestamp
//! without time zone (`timestamp_naive`), `:timestamptz` the zoned one (`timestamp`), and
//! `:datetime` whatever `PostgreSQLAdapter.datetime_type` says (`datetime`).
use loco_orm::migrate::{set_datetime_type, ColumnBuilder, DatetimeType};
use loco_orm::reflect::{DbColumn, DbColumnType, Reflect};
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

/// `with_postgresql_datetime_type(:timestamptz) { .. }`: put back when dropped.
struct DatetimeAs;

impl DatetimeAs {
    fn timestamptz() -> Self {
        set_datetime_type(DatetimeType::Timestamptz);
        Self
    }
}

impl Drop for DatetimeAs {
    fn drop(&mut self) {
        set_datetime_type(DatetimeType::Timestamp);
    }
}

/// `setup`: `create_table(:strings) { |t| t.string :somedate }`.
async fn strings() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("strings", |t| {
            t.id();
            t.string("somedate").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `connection.columns(:strings).find { |c| c.name == "somedate" }`.
async fn somedate(m: &Mig) -> DbColumn {
    m.db()
        .schema()
        .column("strings", "somedate")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .unwrap_or_else(|| panic!("no column somedate"))
}

/// Rails' `column.type` of a timestamp column: without a zone it is `:datetime`, with one
/// `:timestamptz`; when `datetime_type` is `:timestamptz` they swap names.
fn rails_type(c: &DbColumn, timestamptz_mode: bool) -> Sym {
    let zoned = matches!(c.ty, DbColumnType::MomentTz);
    Sym::new(match (zoned, timestamptz_mode) {
        (false, false) => "datetime",
        (true, false) => "timestamptz",
        (false, true) => "timestamp",
        (true, true) => "datetime",
    })
}

/// The `.timestamp_naive()` / `.timestamp()` / `.datetime()` of the new type.
type Kind = fn(&mut ColumnBuilder) -> &mut ColumnBuilder;

async fn change(m: &mut Mig, kind: Kind, using: Option<&'static str>, array: bool) {
    m.apply(move |s| {
        let change = s.change_column("strings", "somedate", |c| {
            if array {
                c.array(|e| {
                    kind(e);
                });
            } else {
                kind(c);
            }
            c.null();
        });
        match using {
            Some(expr) => change.using(expr),
            None => change.cast_as(),
        };
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_string_to_date() {
    if rails_skipped() {
        return;
    }
    let mut m = strings().await;

    change(
        &mut m,
        ColumnBuilder::timestamp_naive,
        Some("CAST(\"somedate\" AS timestamp)"),
        false,
    )
    .await;
    let c = somedate(&m).await;
    check("L24", &rails_type(&c, false));
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol() {
    if rails_skipped() {
        return;
    }
    let mut m = strings().await;

    change(&mut m, ColumnBuilder::timestamp_naive, None, false).await;
    let c = somedate(&m).await;
    check("L29", &rails_type(&c, false));
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol_with_timestamptz() {
    if rails_skipped() {
        return;
    }
    let mut m = strings().await;

    change(&mut m, ColumnBuilder::timestamp, None, false).await;
    let c = somedate(&m).await;
    check("L34", &rails_type(&c, false));
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol_using_datetime() {
    if rails_skipped() {
        return;
    }
    let mut m = strings().await;

    change(&mut m, ColumnBuilder::datetime, None, false).await;
    let c = somedate(&m).await;
    check("L39", &rails_type(&c, false));
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol_using_timestamp_with_timestamptz_as_default(
) {
    if rails_skipped() {
        return;
    }
    let mut m = strings().await;
    let _as = DatetimeAs::timestamptz();
    change(&mut m, ColumnBuilder::timestamp_naive, None, false).await;
    let c = somedate(&m).await;
    check("L45", &rails_type(&c, true));
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol_with_timestamptz_as_default(
) {
    if rails_skipped() {
        return;
    }
    let mut m = strings().await;
    let _as = DatetimeAs::timestamptz();
    change(&mut m, ColumnBuilder::timestamp, None, false).await;
    let c = somedate(&m).await;
    check("L52", &rails_type(&c, true));
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol_using_datetime_with_timestamptz_as_default(
) {
    if rails_skipped() {
        return;
    }
    let mut m = strings().await;
    let _as = DatetimeAs::timestamptz();
    change(&mut m, ColumnBuilder::datetime, None, false).await;
    let c = somedate(&m).await;
    check("L59", &rails_type(&c, true));
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_array() {
    if rails_skipped() {
        return;
    }
    let mut m = strings().await;

    change(&mut m, ColumnBuilder::timestamp_naive, None, true).await;
    let c = somedate(&m).await;
    check("L66", &rails_type(&c, false));
    check("L67", &c.array);
}
