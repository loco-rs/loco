//! A `#[column(decimal(p, s))]` read casts as Rails' decimal type does (unit XE, D1854; activemodel `type/decimal.rb`
//! `cast_value`, `convert_float_to_big_decimal`, `apply_scale`): rounded to the scale, then to `p` significant digits.
//! SQLite keeps a decimal as a float or an integer, so it can hold more than the column declares; PostgreSQL's
//! `numeric(p, s)` cannot, and the cast changes nothing there. SQLite always, Postgres when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::str::FromStr;

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xe_dc_items")]
pub struct Item {
    pub id: Id<Item>,
    #[column(decimal(12, 2))]
    pub amount: Decimal,
    #[column(decimal(12, 2))]
    pub maybe: Option<Decimal>,
    pub plain: Decimal,
}

fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

async fn amounts(db: &Db) -> Result<Vec<(Decimal, Option<Decimal>, Decimal)>> {
    Ok(Item::query()
        .order(Item::id)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|i| (i.amount, i.maybe, i.plain))
        .collect())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE xe_dc_items (id INTEGER PRIMARY KEY AUTOINCREMENT, amount decimal(12,2) NOT NULL, maybe decimal(12,2), plain decimal NOT NULL)")
        .run().on(&db)
        .await?;
    // 19999999999.98 has 13 digits: a 12-digit column reads it as 20000000000.0; the third digit of a cent rounds half up.
    raw::execute("INSERT INTO xe_dc_items (amount, maybe, plain) VALUES (19999999999.98, 1.005, 19999999999.98), (12.345, NULL, 1.2345)")
        .run().on(&db)
        .await?;
    let rows = amounts(&db).await?;
    assert_eq!(rows[0].0, d("20000000000.0"));
    assert_eq!(rows[0].1, Some(d("1.01")));
    assert_eq!(rows[0].2, d("19999999999.98")); // no column precision: read as stored
    assert_eq!(rows[1].0, d("12.35"));
    assert_eq!(rows[1].1, None);
    assert_eq!(rows[1].2, d("1.2345"));
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xe_decimal_cast: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS xe_dc_items")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE xe_dc_items (id bigserial PRIMARY KEY, amount numeric(12,2) NOT NULL, maybe numeric(12,2), plain numeric NOT NULL)")
        .run().on(&db)
        .await?;
    raw::execute("INSERT INTO xe_dc_items (amount, maybe, plain) VALUES (9999999999.98, 1.005, 19999999999.98), (12.345, NULL, 1.2345)")
        .run().on(&db)
        .await?;
    let rows = amounts(&db).await?;
    // numeric(12, 2) holds what it declares: nothing is left to cast.
    assert_eq!(rows[0].0, d("9999999999.98"));
    assert_eq!(rows[0].1, Some(d("1.01")));
    assert_eq!(rows[0].2, d("19999999999.98"));
    assert_eq!(rows[1].0, d("12.35"));
    assert_eq!(rows[1].2, d("1.2345"));
    raw::execute("DROP TABLE xe_dc_items").run().on(&db).await?;
    Ok(())
}
