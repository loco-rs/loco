//! `money` (D966): `SUM`, reading a column on its own, `update_all`, and a typed column default.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, Direction, Migrations, Migrator, Schema};
use loco_orm::pg::Money;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d966_prices")]
pub struct Price {
    pub id: Id<Price>,
    pub name: String,
    pub cost: Option<Money>,
}

fn m(s: &str) -> Money {
    Money(s.parse().unwrap())
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("d966_prices", |t| {
            t.id();
            t.string("name");
            t.money("cost")
                .default(Money("9.99".parse().unwrap()))
                .null();
        });
    }
}

#[tokio::test]
async fn money_features() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d966_money: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d966_prices")
        .run()
        .on(&db)
        .await?;
    // The migration's typed default, as PostgreSQL gets it (the shared migration table is left
    // alone: other tests own it).
    let plan = Migrator::new(&db, Migrations::new().add(1, "d966", Create))
        .plan(Direction::Up, Dialect::Postgres)?
        .join(";");
    assert!(
        plan.contains(r#""cost" money DEFAULT '9.99'::money"#),
        "{plan}"
    );
    raw::execute(
        "CREATE TABLE d966_prices (id bigserial PRIMARY KEY, name text NOT NULL, \
         cost money DEFAULT 9.99)",
    )
    .run()
    .on(&db)
    .await?;

    let defaulted = Price::new().set(Price::name, "d").create().on(&db).await?;
    assert_eq!(
        Price::find(defaulted.id).on(&db).await?.cost,
        Some(m("9.99"))
    );
    Price::new()
        .set(Price::name, "a")
        .set(Price::cost, m("1.50"))
        .create()
        .on(&db)
        .await?;
    Price::new()
        .set(Price::name, "b")
        .set(Price::cost, m("2.25"))
        .create()
        .on(&db)
        .await?;

    // SUM(money) is money.
    let total = Price::query()
        .filter(Price::name.ne("d"))
        .sum(Price::cost)
        .on(&db)
        .await?;
    assert_eq!(total, Some(m("3.75")));

    // A column read on its own.
    let mut costs = Price::query()
        .filter(Price::name.ne("d"))
        .select(Price::cost)
        .all()
        .on(&db)
        .await?;
    costs.sort();
    assert_eq!(costs, [Some(m("1.50")), Some(m("2.25"))]);

    // update_all with a money value.
    let n = Price::query()
        .filter(Price::name.eq("a"))
        .change()
        .set(Price::cost, m("7.00"))
        .update_all()
        .on(&db)
        .await?;
    assert_eq!(n, 1);
    assert_eq!(
        Price::query()
            .filter(Price::cost.eq(m("7.00")))
            .count()
            .on(&db)
            .await?,
        1
    );
    Ok(())
}
