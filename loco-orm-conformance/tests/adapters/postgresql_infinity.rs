//! `adapters/postgresql/infinity_test.rb` (D2910): `infinity` in float, `timestamp` and `date` columns.
use loco_orm::migrate::prelude::*;
use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use loco_orm::types::AttributeInput;
use loco_orm::zone::{with_zone, InfinitableZoned, TimeZone};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_held, rails_skipped, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use serde_json::{json, Value};

#[model(table_name = "postgresql_infinities")]
pub struct PostgresqlInfinity {
    pub id: Id<PostgresqlInfinity>,
    pub float: Option<f64>,
    pub datetime: Option<Infinitable<NaiveDateTime>>,
    pub date: Option<Infinitable<Date>>,
}

loco_orm_conformance::ser_model!(PostgresqlInfinity);

/// `Float::INFINITY` read from a date or datetime column.
#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn inf<T>(v: &Option<Infinitable<T>>) -> Value {
    match v {
        Some(Infinitable::Infinity) => json!({"__float": "Infinity"}),
        Some(Infinitable::NegInfinity) => json!({"__float": "-Infinity"}),
        Some(Infinitable::Finite(_)) => json!("finite"),
        None => Value::Null,
    }
}

/// `setup`: `create_table(:postgresql_infinities) { |t| t.float; t.datetime; t.date }`.
async fn with_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("postgresql_infinities", |t| {
            t.id();
            t.float("float").null();
            t.datetime("datetime").null();
            t.date("date").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m.db().on_statement(loco_orm_conformance::sql::record);
    m
}

/// `relation.to_sql`.
fn to_sql_star(q: &Query<PostgresqlInfinity, PostgresqlInfinity, ()>) -> String {
    q.to_sql_inline(loco_orm::Dialect::Postgres).unwrap()
}

/// The text of both statements, or the two texts when they differ.
fn same_text(a: String, b: String) -> String {
    if a == b {
        a
    } else {
        format!("{a} / {b}")
    }
}

async fn reload(m: &Mig, id: Id<PostgresqlInfinity>) -> PostgresqlInfinity {
    PostgresqlInfinity::find(id).on(m.db()).await.unwrap()
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_type_casting_infinity_on_a_float_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let r = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::float, Some(f64::INFINITY))
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L27", &reload(&m, r.id).await.float);
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_update_all_with_infinity_on_a_float_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let r = PostgresqlInfinity::new().create().on(m.db()).await.unwrap();
    PostgresqlInfinity::filter(PostgresqlInfinity::id.ne(Id::new(0)))
        .change()
        .set(PostgresqlInfinity::float, Some(f64::INFINITY))
        .update_all()
        .on(m.db())
        .await
        .unwrap();
    check("L43", &reload(&m, r.id).await.float);
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_type_casting_infinity_on_a_datetime_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let r = PostgresqlInfinity::new()
        .set(
            PostgresqlInfinity::datetime,
            "infinity".parse::<Infinitable<NaiveDateTime>>().ok(),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L49", &inf(&reload(&m, r.id).await.datetime));
    let r = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::datetime, Some(Infinitable::Infinity))
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L53", &inf(&reload(&m, r.id).await.datetime));
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_type_casting_infinity_on_a_date_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let r = PostgresqlInfinity::new()
        .set(
            PostgresqlInfinity::date,
            "infinity".parse::<Infinitable<Date>>().ok(),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L59", &inf(&reload(&m, r.id).await.date));
    let r = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::date, Some(Infinitable::Infinity))
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L63", &inf(&reload(&m, r.id).await.date));
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_update_all_with_infinity_on_a_datetime_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let r = PostgresqlInfinity::new().create().on(m.db()).await.unwrap();
    PostgresqlInfinity::filter(PostgresqlInfinity::id.ne(Id::new(0)))
        .change()
        .set(PostgresqlInfinity::datetime, Some(Infinitable::Infinity))
        .update_all()
        .on(m.db())
        .await
        .unwrap();
    check("L70", &inf(&reload(&m, r.id).await.datetime));
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_where_clause_with_infinite_range_on_a_datetime_column(
) {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let now = chrono::Utc::now().naive_utc();
    let _r = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::datetime, Some(Infinitable::Finite(now)))
        .create()
        .on(m.db())
        .await
        .unwrap();
    // `where(datetime: "-infinity".."infinity")`: both ends are cast from text.
    let end = |text: &str| text.parse::<Infinitable<NaiveDateTime>>().unwrap();
    let string = PostgresqlInfinity::query()
        .filter(PostgresqlInfinity::datetime.in_range(end("-infinity")..=end("infinity")));
    let sql = to_sql_star(&string);
    check("L100", &string.take().on(m.db()).await.unwrap());
    let infinity = PostgresqlInfinity::query().filter(
        PostgresqlInfinity::datetime.in_range(Infinitable::NegInfinity..=Infinitable::Infinity),
    );
    check("L105", &same_text(sql, to_sql_star(&infinity)));
    check("L103", &infinity.take().on(m.db()).await.unwrap());
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_where_clause_with_infinite_range_on_a_date_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    // `Date.current`: the day the trace was recorded, so the record compares equal on any later day.
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
    let _r = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::date, Some(Infinitable::Finite(today)))
        .create()
        .on(m.db())
        .await
        .unwrap();
    // `where(date: "-infinity".."infinity")`: both ends are cast from text.
    let end = |text: &str| text.parse::<Infinitable<Date>>().unwrap();
    let string = PostgresqlInfinity::query()
        .filter(PostgresqlInfinity::date.in_range(end("-infinity")..=end("infinity")));
    let sql = to_sql_star(&string);
    check("L112", &string.take().on(m.db()).await.unwrap());
    let infinity = PostgresqlInfinity::query().filter(
        PostgresqlInfinity::date.in_range(Infinitable::NegInfinity..=Infinitable::Infinity),
    );
    check("L117", &same_text(sql, to_sql_star(&infinity)));
    check("L115", &infinity.take().on(m.db()).await.unwrap());
}

/// A `Float` as the oracle writes it.
fn float_json(v: Option<f64>) -> Value {
    match v {
        Some(f) if f.is_nan() => json!({"__float": "NaN"}),
        Some(f) if f.is_infinite() => {
            json!({"__float": if f > 0.0 { "Infinity" } else { "-Infinity" }})
        }
        Some(f) => json!(f),
        None => Value::Null,
    }
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_type_casting_string_on_a_float_column() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `PostgresqlInfinity.new(float: "Infinity")`: the string is cast as the float type casts it.
    let cast = |s: &str| {
        let record = PostgresqlInfinity::new()
            .set(PostgresqlInfinity::float, loco_orm::types::cast::float(s));
        record.attribute(PostgresqlInfinity::float)
    };
    check("L32", &float_json(cast("Infinity")));
    check("L34", &float_json(cast("-Infinity")));
    check_held(
        "L36",
        &["assert_predicate"],
        cast("NaN").is_some_and(f64::is_nan),
    );
}

/// The same table with the zone-aware `datetime` column of `time_zone_aware_attributes`.
#[model(table_name = "postgresql_infinities")]
pub struct ZonedInfinity {
    pub id: Id<ZonedInfinity>,
    pub datetime: Option<InfinitableZoned>,
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_assigning_infinity_on_a_datetime_column_with_tz_aware_attributes(
) {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    let shown = |r: &ZonedInfinity| inf(&r.datetime.as_ref().map(|at| at.0));
    with_zone(pacific, async {
        for (created, reloaded, given) in [
            ("L79", "L80", AttributeInput::from("infinity".to_owned())),
            ("L83", "L84", f64::INFINITY.into()),
        ] {
            let r = ZonedInfinity::new()
                .set(
                    ZonedInfinity::datetime,
                    InfinitableZoned::cast(given).unwrap(),
                )
                .create()
                .on(m.db())
                .await
                .unwrap();
            check(created, &shown(&r));
            let r = ZonedInfinity::find(r.id).on(m.db()).await.unwrap();
            check(reloaded, &shown(&r));
        }
        // `BigDecimal::INFINITY`: a decimal holds none here, and the record holds the same infinity.
        let r = ZonedInfinity::new()
            .set(
                ZonedInfinity::datetime,
                InfinitableZoned::cast(f64::INFINITY).unwrap(),
            )
            .create()
            .on(m.db())
            .await
            .unwrap();
        let infinite = |r: &ZonedInfinity| {
            r.datetime
                .as_ref()
                .is_some_and(|at| at.0 == Infinitable::Infinity)
        };
        check_held("L87", &["assert_equal"], infinite(&r));
        let r = ZonedInfinity::find(r.id).on(m.db()).await.unwrap();
        check_held("L88", &["assert_equal"], infinite(&r));
    })
    .await;
}
