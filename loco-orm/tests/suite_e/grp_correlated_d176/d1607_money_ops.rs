//! `money` arithmetic and predicates (D1607): `+`, `-`, `*`, `/`, ratio, `cash_words`, comparison
//! and ordering, migration DDL. PostgreSQL only; SQLite reports `Unsupported`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, Direction, Migrations, Migrator, Schema};
use loco_orm::pg::{Money, MoneyOps};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d1607_prices")]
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
        s.create_table("d1607_prices", |t| {
            t.id();
            t.string("name");
            t.money("cost").null();
        });
    }
}

#[test]
fn sql_snapshots_and_ddl() -> Result<()> {
    let cases: [(&str, Query<Price>, &str); 3] = [
        (
            "plus",
            Price::query().filter(Price::cost.plus(m("1.00")).gt(m("2.00"))),
            r#""d1607_prices"."cost" + "#,
        ),
        (
            "times",
            Price::query().filter(Price::cost.times(1.5f64).gt(m("2.00"))),
            r#""d1607_prices"."cost" * "#,
        ),
        (
            "words",
            Price::query().filter(Price::cost.cash_words().eq("x")),
            r#"cash_words("d1607_prices"."cost")"#,
        ),
    ];
    for (name, q, want) in cases {
        let pg = q.clone().select(Price::id).to_sql(Dialect::Postgres)?;
        assert!(pg.contains(want), "{name}: {pg}");
        assert!(
            q.select(Price::id).to_sql(Dialect::Sqlite).is_err(),
            "{name}: sqlite must refuse"
        );
    }
    Ok(())
}

#[tokio::test]
async fn money_ops() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1607_money_ops: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1607_prices")
        .run()
        .on(&db)
        .await?;
    let plan = Migrator::new(&db, Migrations::new().add(1, "d1607", Create))
        .plan(Direction::Up, Dialect::Postgres)?
        .join(";");
    assert!(plan.contains(r#""cost" money"#), "{plan}");
    raw::execute(
        "CREATE TABLE d1607_prices (id bigserial PRIMARY KEY, name text NOT NULL, cost money)",
    )
    .run()
    .on(&db)
    .await?;
    for (n, c) in [("a", "10.00"), ("b", "2.50"), ("c", "7.25")] {
        Price::new()
            .set(Price::name, n)
            .set(Price::cost, m(c))
            .create()
            .on(&db)
            .await?;
    }
    Price::new()
        .set(Price::name, "none")
        .create()
        .on(&db)
        .await?;

    let one = |n: &str| Price::query().filter(Price::name.eq(n.to_owned()));
    let sum: (Option<Money>,) = one("a")
        .select((Price::cost.plus(m("0.05")),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(sum.0, Some(m("10.05")));
    let diff: (Option<Money>,) = one("a")
        .select((Price::cost.minus(m("0.01")),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(diff.0, Some(m("9.99")));
    let times: (Option<Money>,) = one("c")
        .select((Price::cost.times(2.0f64),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(times.0, Some(m("14.50")));
    let div: (Option<Money>,) = one("a")
        .select((Price::cost.divided_by(4.0f64),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(div.0, Some(m("2.50")));
    let ratio: (Option<f64>,) = one("a")
        .select((Price::cost.ratio(m("2.50")),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(ratio.0, Some(4.0));
    let words: (Option<String>,) = one("b")
        .select((Price::cost.cash_words(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(words.0.as_deref(), Some("Two dollars and fifty cents"));

    // Comparison and ordering, NULL excluded.
    let pricey: Vec<String> = Price::query()
        .filter(Price::cost.gt(m("5.00")))
        .order(Price::cost)
        .all()
        .on(&db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(pricey, ["c", "a"]);
    let between = Price::query()
        .filter(Price::cost.between(m("2.50"), m("7.25")))
        .count()
        .on(&db)
        .await?;
    assert_eq!(between, 2);
    let doubled = Price::query()
        .filter(Price::cost.times(2.0f64).ge(m("20.00")))
        .count()
        .on(&db)
        .await?;
    assert_eq!(doubled, 1);
    Ok(())
}
