//! `adapters/postgresql/date_test.rb` (D2910): `infinity` and dates before the common era in a `date` column.
use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

/// `Topic` as these tests use it: its `last_read` date.
#[model(table_name = "topics")]
pub struct PgDateTopic {
    pub id: Id<PgDateTopic>,
    pub last_read: Option<Infinitable<Date>>,
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "called with `&row.column` at every call site"
)]
fn inf(v: &Infinitable<Date>) -> Value {
    match v {
        Infinitable::Infinity => json!({"__float": "Infinity"}),
        Infinitable::NegInfinity => json!({"__float": "-Infinity"}),
        Infinitable::Finite(d) => json!(d.format("%Y-%m-%d").to_string()),
    }
}

/// `Topic.find_by_sql("SELECT '<text>'::date AS last_read").first.last_read`.
async fn selected(tx: &Transaction<'_>, text: &str) -> Infinitable<Date> {
    raw::query::<(Infinitable<Date>,)>(&format!("SELECT '{text}'::date AS last_read"))
        .all()
        .on(tx)
        .await
        .unwrap()
        .remove(0)
        .0
}

#[tokio::test]
async fn adapters__postgresql__date__test_load_infinity_and_beyond() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let up = selected(&tx, "infinity").await;
    check("L9", &up.is_infinite());
    check("L10", &inf(&up));
    let down = selected(&tx, "-infinity").await;
    check("L13", &down.is_infinite());
    check("L14", &inf(&down));
}

#[tokio::test]
async fn adapters__postgresql__date__test_save_infinity_and_beyond() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let up = PgDateTopic::new()
        .set(PgDateTopic::last_read, Some(Infinitable::Infinity))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L19", &inf(&up.last_read.unwrap()));
    let down = PgDateTopic::new()
        .set(PgDateTopic::last_read, Some(Infinitable::NegInfinity))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L22", &inf(&down.last_read.unwrap()));
}

/// Create a topic with `date` as `last_read` and read it back.
async fn round_trip(tx: &Transaction<'_>, date: Date) -> Value {
    let t = PgDateTopic::new()
        .set(PgDateTopic::last_read, Some(Infinitable::Finite(date)))
        .create()
        .on(tx)
        .await
        .unwrap();
    let back = PgDateTopic::find(t.id).on(tx).await.unwrap();
    inf(&back.last_read.unwrap())
}

#[tokio::test]
async fn adapters__postgresql__date__test_bc_date() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Date.new(0) - 1.week`
    let date = Date::from_ymd_opt(0, 1, 1).unwrap() - chrono::Duration::weeks(1);
    check("L28", &round_trip(&tx, date).await);
}

#[tokio::test]
async fn adapters__postgresql__date__test_bc_date_leap_year() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Time.utc(-4, 2, 29).to_date`: Ruby's `Time.utc` normalises 2/29 of a non-leap year to March 1st
    // plus; the recorded value is the date Rails stored.
    let date = Date::from_ymd_opt(-4, 3, 2).unwrap();
    check("L34", &round_trip(&tx, date).await);
}

#[tokio::test]
async fn adapters__postgresql__date__test_bc_date_year_zero() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Time.utc(0, 4, 7).to_date` is 0000-04-09 (Ruby's Time year-zero offset).
    let date = Date::from_ymd_opt(0, 4, 9).unwrap();
    check("L40", &round_trip(&tx, date).await);
}
