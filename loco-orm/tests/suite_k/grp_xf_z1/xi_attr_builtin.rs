//! The attribute types Rails names: `DecimalAttr<P, S>`, `BooleanAttr`, `DateAttr`, `JsonAttr`; the date forms
//! `DD/MM/YYYY` and `YYYYMMDD`; and an attribute default that the database does not supply is a change of a new record.
//! SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::cast::{BooleanAttr, DateAttr, DecimalAttr, ExactDecimalAttr, JsonAttr};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{Attr, AttributeInput};
use rust_decimal::Decimal;
use serde_json::json;

type D = DecimalAttr<5, 2>;

fn price_default() -> Attr<D> {
    Attr::<D>::cast("1.239").unwrap().unwrap()
}

#[model(table_name = "xi_attr_things")]
pub struct Thing {
    pub id: Id<Thing>,
    #[column(initial = price_default)]
    pub price: Option<Attr<D>>,
    pub flag: Option<Attr<BooleanAttr>>,
    pub born: Option<Attr<DateAttr>>,
    pub cfg: Option<Attr<JsonAttr>>,
}

fn dec(s: &str) -> Decimal {
    Decimal::from_str_exact(s).unwrap()
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for s in ddl {
        raw::execute(s).run().on(db).await?;
    }
    let d = |i: AttributeInput| Attr::<D>::cast(i).unwrap().map(|a| a.0);
    assert_eq!(d("12.345".into()), Some(dec("12.35")));
    assert_eq!(d("-1.005".into()), Some(dec("-1.01")));
    assert_eq!(d(7i64.into()), Some(dec("7")));
    assert_eq!(d(1.005f64.into()), Some(dec("1.01")));
    assert_eq!(d("abc".into()), Some(Decimal::ZERO));
    assert_eq!(d("".into()), None);

    let b = |i: AttributeInput| Attr::<BooleanAttr>::cast(i).unwrap().map(|a| a.0);
    assert_eq!(
        [
            b(1i64.into()),
            b(0i64.into()),
            b("f".into()),
            b("off".into()),
            b("no".into()),
            b("".into())
        ],
        [
            Some(true),
            Some(false),
            Some(false),
            Some(false),
            Some(true),
            None
        ]
    );
    // Rails' FALSE_VALUES is a Set: 0.0 is not 0.
    assert_eq!(b(0.0f64.into()), Some(true));

    let date = |s: &str| Attr::<DateAttr>::cast(s).unwrap().map(|a| a.0.to_string());
    assert_eq!(date("03/04/2026").as_deref(), Some("2026-04-03"));
    assert_eq!(date("20260304").as_deref(), Some("2026-03-04"));
    assert_eq!(date("2026-13-45"), None);

    let j = Attr::<JsonAttr>::cast(json!({"a": 1})).unwrap().unwrap();
    assert_eq!(
        <JsonAttr as loco_orm::types::AttributeType>::serialize(&j.0),
        r#"{"a":1}"#
    );
    assert_eq!(
        <JsonAttr as loco_orm::types::AttributeType>::deserialize("not json".into()),
        json!(null)
    );
    assert_eq!(
        Attr::<JsonAttr>::cast("{\"x\":1}").unwrap().unwrap().0,
        json!("{\"x\":1}")
    );

    // A default the database does not supply is a change from NULL.
    let shape = Thing::new();
    let changes = shape.changes();
    assert_eq!(changes.len(), 1);
    assert!(changes[0].column().is(Thing::price));
    assert_eq!(changes[0].now(Thing::price).map(|a| a.0), Some(dec("1.24")));

    let t = Thing::new()
        .set(Thing::flag, Attr::<BooleanAttr>::cast("t").unwrap())
        .set(Thing::born, Attr::<DateAttr>::cast("2026-06-07").unwrap())
        .set(Thing::cfg, Attr::<JsonAttr>::cast(json!([1, 2])).unwrap())
        .create()
        .on(db)
        .await?;
    let r = Thing::find(t.id).on(db).await?;
    assert_eq!(r.price.map(|a| a.0), Some(dec("1.24")));
    assert_eq!(r.flag.map(|a| a.0), Some(true));
    assert_eq!(
        r.born.map(|a| a.0.to_string()).as_deref(),
        Some("2026-06-07")
    );
    assert_eq!(r.cfg.map(|a| a.0), Some(json!([1, 2])));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &["CREATE TABLE xi_attr_things (id INTEGER PRIMARY KEY AUTOINCREMENT, price DECIMAL(5,2), flag BOOLEAN, born DATE, cfg TEXT)"]).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_attr_builtin: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &["DROP TABLE IF EXISTS xi_attr_things", "CREATE TABLE xi_attr_things (id bigserial PRIMARY KEY, price numeric(5,2), flag boolean, born date, cfg text)"],
    )
    .await?;
    raw::execute("DROP TABLE xi_attr_things")
        .run()
        .on(&db)
        .await?;
    Ok(())
}

#[test]
fn a_decimal_without_precision_is_not_rounded() {
    let cast = |input: AttributeInput| {
        Attr::<ExactDecimalAttr>::cast(input)
            .unwrap()
            .map(|a| a.0.to_string())
    };
    assert_eq!(cast(12.3.into()).as_deref(), Some("12.3"));
    assert_eq!(cast("1.23456789".into()).as_deref(), Some("1.23456789"));
    assert_eq!(cast(7.into()).as_deref(), Some("7"));
    assert_eq!(cast("".into()), None);
}

#[test]
fn a_date_time_reads_its_zone() {
    let cast = |text: &str| {
        Attr::<loco_orm::types::DateTimeAttr<6>>::cast(text)
            .unwrap()
            .map(|a| a.0.to_string())
    };
    for text in [
        "1999-12-31 12:34:56 UTC",
        "1999-12-31T12:34:56Z",
        "1999-12-31 07:34:56 EST",
        "1999-12-31 17:34:56 +05",
        "1999-12-31T18:04:56+05:30",
        "1999-12-31 12:34:56",
    ] {
        assert_eq!(cast(text).as_deref(), Some("1999-12-31 12:34:56"), "{text}");
    }
    assert_eq!(
        cast("1999-12-31 12:34 UTC").as_deref(),
        Some("1999-12-31 12:34:00")
    );
    assert_eq!(cast("1999-12-31").as_deref(), Some("1999-12-31 00:00:00"));
}
