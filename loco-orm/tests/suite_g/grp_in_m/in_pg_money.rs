//! D1826: Rails' money string cast (`money_test.rb`): separators, signs, parentheses, linear time.
#![allow(clippy::unwrap_used, clippy::panic)]

use loco_orm::pg::Money;
use loco_orm::prelude::*;
use loco_orm::raw;

fn m(s: &str) -> Money {
    Money(s.parse().unwrap())
}

#[test]
fn money_type_cast() {
    for (s, n) in [
        ("12,345,678.12", "12345678.12"),
        ("12.345.678,12", "12345678.12"),
        ("0.12", "0.12"),
        ("0,12", "0.12"),
    ] {
        let pos = m(n);
        let neg = Money(-pos.0);
        assert_eq!(Money::cast(s), pos, "{s}");
        assert_eq!(Money::cast(&format!("${s}")), pos);
        assert_eq!(Money::cast(&format!("-{s}")), neg);
        assert_eq!(Money::cast(&format!("-${s}")), neg);
        assert_eq!(Money::cast(&format!("({s})")), neg);
        assert_eq!(Money::cast(&format!("(${s})")), neg);
    }
}

#[test]
fn money_cast_is_linear() {
    let t = std::time::Instant::now();
    assert_eq!(
        Money::cast(&format!("${}.11!", ",".repeat(100_000))),
        m("0")
    );
    assert_eq!(
        Money::cast(&format!("${},11!", ".".repeat(100_000))),
        m("0")
    );
    assert!(t.elapsed() < std::time::Duration::from_millis(500));
}

#[tokio::test]
async fn postgres_money_values_and_string_update() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS in_wealth")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE in_wealth (id bigserial PRIMARY KEY, wealth money)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO in_wealth (wealth) VALUES ('567.89'::money), ('-567.89'::money)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let rows = Wealth::query()
        .order(Wealth::id)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows[0].wealth, Some(m("567.89")));
    assert_eq!(rows[1].wealth, Some(m("-567.89")));
    // update_all with a string, a decimal and a number all land as money.
    for v in [
        Money::cast("$123,456.78"),
        m("123456.78"),
        Money(Decimal::new(12_345_678, 2)),
    ] {
        Wealth::query()
            .filter(Wealth::wealth.is_not_null())
            .change()
            .set(Wealth::wealth, v)
            .update_all()
            .on(&db)
            .await
            .unwrap();
        let r = Wealth::query()
            .order(Wealth::id)
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(r.wealth, Some(m("123456.78")));
    }
    raw::execute("DROP TABLE in_wealth")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[model(table_name = "in_wealth")]
pub struct Wealth {
    pub id: Id<Wealth>,
    pub wealth: Option<Money>,
}
