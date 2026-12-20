//! `adapters/postgresql/infinity_test.rb` (D2910): `infinity` in float, `timestamp` and `date` columns.
use loco_orm::migrate::prelude::*;
use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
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
    let all = || {
        PostgresqlInfinity::query().filter(
            PostgresqlInfinity::datetime.in_range(Infinitable::NegInfinity..=Infinitable::Infinity),
        )
    };
    let found = all().take().on(m.db()).await;
    check("L100", &found.as_ref().ok().and_then(|f| f.as_ref()));
    check("L103", &found.as_ref().ok().and_then(|f| f.as_ref()));
    check("L105", &to_sql_star(&all()));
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
    let all = || {
        PostgresqlInfinity::query().filter(
            PostgresqlInfinity::date.in_range(Infinitable::NegInfinity..=Infinitable::Infinity),
        )
    };
    let found = all().take().on(m.db()).await;
    check("L112", &found.as_ref().ok().and_then(|f| f.as_ref()));
    check("L115", &found.as_ref().ok().and_then(|f| f.as_ref()));
    check("L117", &to_sql_star(&all()));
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
    let cast = |s: &str| loco_orm::types::cast::float(s);
    check("L32", &float_json(cast("Infinity")));
    check("L34", &float_json(cast("-Infinity")));
    loco_orm_conformance::oracle::check_held(
        "L36",
        &["assert_predicate"],
        cast("NaN").is_some_and(f64::is_nan),
    );
}

#[tokio::test]
async fn adapters__postgresql__infinity__test_assigning_infinity_on_a_datetime_column_with_tz_aware_attributes(
) {
    if rails_skipped() {
        return;
    }
    // `in_time_zone "Pacific Time (US & Canada)"`: a zone-aware column reads infinity as it reads it in UTC; the
    // value is `Infinitable::Infinity` either way (a zone is applied to finite times only).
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
    check("L79", &inf(&r.datetime));
    check("L80", &inf(&reload(&m, r.id).await.datetime));
    let r = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::datetime, Some(Infinitable::Infinity))
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L83", &inf(&r.datetime));
    check("L84", &inf(&reload(&m, r.id).await.datetime));
    // `BigDecimal::INFINITY`: kept as given by Rails; here the same infinite value.
    let r = PostgresqlInfinity::new()
        .set(PostgresqlInfinity::datetime, Some(Infinitable::Infinity))
        .create()
        .on(m.db())
        .await
        .unwrap();
    loco_orm_conformance::oracle::check_held(
        "L87",
        &["assert_equal"],
        r.datetime == Some(Infinitable::Infinity),
    );
    check("L88", &inf(&reload(&m, r.id).await.datetime));
}
