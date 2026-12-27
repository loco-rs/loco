//! `adapters/postgresql/interval_test.rb` (D2911): `interval` columns, with a precision, in an array and with a default.
use loco_orm::migrate::prelude::*;
use loco_orm::pg::{IntervalText, PgInterval};
use loco_orm::prelude::*;
use loco_orm::sql::avg_interval;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

#[model(table_name = "interval_data_types")]
pub struct IntervalDataType {
    pub id: Id<IntervalDataType>,
    pub maximum_term: Option<PgInterval>,
    pub minimum_term: Option<PgInterval>,
    #[column(default)]
    pub default_term: Option<PgInterval>,
    pub all_terms: Option<Vec<PgInterval>>,
    /// `attribute :legacy_term, :string`
    pub legacy_term: Option<IntervalText>,
}

/// `setup`.
async fn with_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("interval_data_types", |t| {
            t.id();
            t.interval("maximum_term").null();
            t.interval("minimum_term").precision(3).null();
            t.interval("default_term").default("P3Y").null();
            t.interval("all_terms")
                .array(|e| {
                    e.interval();
                })
                .null();
            t.interval("legacy_term").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn iso(v: &Option<PgInterval>) -> Value {
    v.map_or(Value::Null, |i| json!(i.iso8601()))
}

/// The `setup` assertions: `@column_max.precision` is nil and `@column_min.precision` is 3.
async fn precisions(m: &Mig) -> (Option<u32>, Option<u32>) {
    let schema = m.db().schema();
    let max = schema
        .column("interval_data_types", "maximum_term")
        .await
        .unwrap()
        .unwrap();
    let min = schema
        .column("interval_data_types", "minimum_term")
        .await
        .unwrap()
        .unwrap();
    (max.precision, min.precision)
}

#[tokio::test]
async fn adapters__postgresql__interval__test_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let schema = m.db().schema();
    let max = schema
        .column("interval_data_types", "maximum_term")
        .await
        .unwrap()
        .unwrap();
    let min = schema
        .column("interval_data_types", "minimum_term")
        .await
        .unwrap()
        .unwrap();
    let (pmax, pmin) = precisions(&m).await;
    check("L28", &pmax);
    check("L29", &pmin);
    check("L37", &Sym::new(&max.rails_type()));
    check("L38", &Sym::new(&min.rails_type()));
    check("L39", &max.sql_type);
    check("L40", &min.sql_type);
}

#[tokio::test]
async fn adapters__postgresql__interval__test_interval_type() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let max = PgInterval::years(6)
        .plus(PgInterval::months(5))
        .plus(PgInterval::days(4))
        .plus(PgInterval::hours(3))
        .plus(PgInterval::minutes(2))
        .plus(PgInterval::seconds(1));
    // `6.234567.seconds`
    let min = PgInterval::years(1)
        .plus(PgInterval::months(2))
        .plus(PgInterval::days(3))
        .plus(PgInterval::hours(4))
        .plus(PgInterval::minutes(5))
        .plus(PgInterval::new(0, 0, 6_234_567));
    IntervalDataType::new()
        .set(IntervalDataType::maximum_term, Some(max))
        .set(IntervalDataType::minimum_term, Some(min))
        .set(
            IntervalDataType::all_terms,
            Some(vec![
                PgInterval::months(1),
                PgInterval::years(1),
                PgInterval::hours(1),
            ]),
        )
        .set(
            IntervalDataType::legacy_term,
            Some(IntervalText::new("33 years")),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    let i = IntervalDataType::query()
        .last()
        .on(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L51", &iso(&i.maximum_term));
    check("L52", &iso(&i.minimum_term));
    check("L53", &iso(&i.default_term));
    check(
        "L54",
        &i.all_terms
            .as_ref()
            .map(|v| v.iter().map(|t| t.iso8601()).collect::<Vec<_>>()),
    );
    check("L55", &i.legacy_term.map(|t| t.0));
}

#[tokio::test]
async fn adapters__postgresql__interval__test_interval_type_cast_from_invalid_string() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    // Rails casts "1 year 2 minutes" (not ISO 8601) to nil.
    let i = IntervalDataType::new()
        .set(
            IntervalDataType::maximum_term,
            PgInterval::parse_iso8601("1 year 2 minutes"),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    let i = IntervalDataType::find(i.id).on(m.db()).await.unwrap();
    check("L61", &iso(&i.maximum_term));
}

#[tokio::test]
async fn adapters__postgresql__interval__test_interval_type_cast_from_numeric() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    // `minimum_term: 36000` (seconds)
    let i = IntervalDataType::new()
        .set(
            IntervalDataType::minimum_term,
            PgInterval::from_seconds(36000.0),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    let i = IntervalDataType::find(i.id).on(m.db()).await.unwrap();
    check("L67", &iso(&i.minimum_term));
}

#[tokio::test]
async fn adapters__postgresql__interval__test_interval_type_cast_string_and_numeric_from_user() {
    if rails_skipped() {
        return;
    }
    let _m = with_table().await;
    let i = IntervalDataType::new()
        .set(
            IntervalDataType::maximum_term,
            PgInterval::parse_iso8601("P1YT2M"),
        )
        .set(
            IntervalDataType::minimum_term,
            PgInterval::parse_iso8601("PT10H"),
        )
        .set(
            IntervalDataType::legacy_term,
            Some(IntervalText::new("P1DT1H")),
        );
    let max: Option<PgInterval> = i.attribute(IntervalDataType::maximum_term);
    check("L72", &max.is_some());
    // The field's type holds text.
    let legacy: Option<String> = i.attribute(IntervalDataType::legacy_term).map(|t| t.0);
    check("L73", &legacy.is_some());
    check("L74", &iso(&max));
    check("L75", &iso(&i.attribute(IntervalDataType::minimum_term)));
    check("L76", &legacy);
}

#[tokio::test]
async fn adapters__postgresql__interval__test_average_interval_type() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    IntervalDataType::new()
        .set(IntervalDataType::maximum_term, Some(PgInterval::years(6)))
        .create()
        .on(m.db())
        .await
        .unwrap();
    IntervalDataType::new()
        .set(IntervalDataType::maximum_term, Some(PgInterval::months(4)))
        .create()
        .on(m.db())
        .await
        .unwrap();
    let value: Vec<Option<PgInterval>> = IntervalDataType::query()
        .select(avg_interval(IntervalDataType::maximum_term))
        .all()
        .on(m.db())
        .await
        .unwrap();
    check(
        "L83",
        &json!({"__duration": value[0].map(loco_orm::pg::PgInterval::iso8601)}),
    );
    // `assert_instance_of ActiveSupport::Duration`: an interval, not a number
    check(
        "L84",
        &value[0].map(|_| json!({"__class": "ActiveSupport::Duration"})),
    );
}
