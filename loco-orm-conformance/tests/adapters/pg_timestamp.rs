//! `adapters/postgresql/timestamp_test.rb`: infinite and BC timestamps (D3014). The time-zone
//! rows are in `postgresql_timestamp_zone.rs`; `test_group_by_date` is ported elsewhere.
use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[model(table_name = "pg_ts_devs")]
pub struct TsDev {
    pub id: Id<TsDev>,
    pub name: String,
    #[timestamp(none)]
    pub updated_at: Option<Infinitable<Timestamp>>,
}

async fn ts_devs(cx: &Cx) {
    raw::execute(
        "CREATE TABLE pg_ts_devs (id bigserial PRIMARY KEY, name text NOT NULL, updated_at timestamptz)",
    )
    .run().on(cx.db())
    .await
    .unwrap();
}

const fn at(y: i32, m: u32, d: u32) -> Timestamp {
    chrono::NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
const fn float_of(v: &Option<Infinitable<Timestamp>>) -> f64 {
    match v {
        Some(Infinitable::Infinity) => f64::INFINITY,
        Some(Infinitable::NegInfinity) => f64::NEG_INFINITY,
        _ => f64::NAN,
    }
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
const fn text_of(v: &Option<Infinitable<Timestamp>>) -> Option<Timestamp> {
    match v {
        Some(Infinitable::Finite(t)) => Some(*t),
        _ => None,
    }
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_save_infinity_and_beyond() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    ts_devs(&cx).await;
    let up = TsDev::new()
        .set(TsDev::name, "aaron")
        .set(TsDev::updated_at, Infinitable::Infinity)
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L141", &float_of(&up.updated_at));
    let down = TsDev::new()
        .set(TsDev::name, "aaron")
        .set(TsDev::updated_at, Infinitable::NegInfinity)
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L144", &float_of(&down.updated_at));
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_load_infinity_and_beyond() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    ts_devs(&cx).await;
    raw::execute(
        "INSERT INTO pg_ts_devs (name, updated_at) VALUES ('up', 'infinity'), ('down', '-infinity')",
    )
    .run().on(cx.db())
    .await
    .unwrap();
    let up = TsDev::find_by(TsDev::name.eq("up"))
        .on(cx.db())
        .await
        .unwrap()
        .unwrap();
    let down = TsDev::find_by(TsDev::name.eq("down"))
        .on(cx.db())
        .await
        .unwrap()
        .unwrap();
    check("L131", &float_of(&up.updated_at).is_infinite());
    check("L135", &float_of(&down.updated_at).is_infinite());
    check(
        "L136",
        &(float_of(&down.updated_at) < 0.0).then_some(f64::NEG_INFINITY),
    );
}

async fn bc(name: &str, date: Timestamp, line: &str) {
    let cx = Cx::isolated(&[]).await;
    ts_devs(&cx).await;
    TsDev::new()
        .set(TsDev::name, name)
        .set(TsDev::updated_at, Infinitable::Finite(date))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let found = TsDev::find_by(TsDev::name.eq(name))
        .on(cx.db())
        .await
        .unwrap()
        .unwrap();
    check(line, &text_of(&found.updated_at));
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_bc_timestamp() {
    if rails_skipped() {
        return;
    }
    bc("aaron", at(0, 1, 1) - chrono::Duration::weeks(1), "L150").await;
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_bc_timestamp_leap_year() {
    if rails_skipped() {
        return;
    }
    bc("taihou", at(-4, 2, 29), "L156").await;
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_bc_timestamp_year_zero() {
    if rails_skipped() {
        return;
    }
    bc("yahagi", at(0, 4, 7), "L162").await;
}
