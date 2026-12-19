//! Unit XF (D2503): `#[column(decimal(p, s))]` rounds an assigned `Decimal` to the column's scale, half away from zero,
//! as Rails' decimal cast does (`BigDecimal#round`), on create, update and `insert_all`; NULL is left alone.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::common;

use std::str::FromStr;

use common::dbs;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Db, Dialect};

#[model(table_name = "xfd_prices")]
pub struct Price {
    pub id: Id<Price>,
    #[column(decimal(12, 2))]
    pub amount: Decimal,
    #[column(decimal(12, 3))]
    pub tax: Option<Decimal>,
}

fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

async fn schema(db: &Db) {
    let pk = if db.dialect() == Dialect::Sqlite {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    } else {
        "bigserial PRIMARY KEY"
    };
    raw::execute("DROP TABLE IF EXISTS xfd_prices")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(&format!(
        "CREATE TABLE xfd_prices (id {pk}, amount numeric(12,2) NOT NULL, tax numeric(12,3))"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
}

#[tokio::test]
async fn an_assigned_decimal_is_rounded_to_the_column_scale_half_away_from_zero() {
    for db in dbs("xf_decimal_scale").await {
        schema(&db).await;
        // Create: 0.005 -> 0.01, 2.675 -> 2.68, -0.005 -> -0.01 (half away from zero, not banker's); NULL stays.
        for (given, want) in [
            ("0.005", "0.01"),
            ("2.675", "2.68"),
            ("-0.005", "-0.01"),
            ("1.004", "1.00"),
        ] {
            let p = Price::new()
                .set(Price::amount, d(given))
                .set(Price::tax, None)
                .create()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(
                Price::find(p.id).on(&db).await.unwrap().amount,
                d(want),
                "{given}"
            );
            assert_eq!(
                p.amount,
                d(want),
                "the record returned by create holds the rounded value too"
            );
        }
        let nulls = Price::new()
            .set(Price::amount, d("1"))
            .set(Price::tax, None)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(Price::find(nulls.id).on(&db).await.unwrap().tax, None);
        let taxed = Price::new()
            .set(Price::amount, d("1"))
            .set(Price::tax, Some(d("0.0005")))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            Price::find(taxed.id).on(&db).await.unwrap().tax,
            Some(d("0.001"))
        );

        // Update.
        let up = taxed
            .change()
            .set(Price::amount, d("9.995"))
            .set(Price::tax, Some(d("0.0015")))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!((up.amount, up.tax), (d("10.00"), Some(d("0.002"))));

        // insert_many.
        Price::insert_all([
            Price::new()
                .set(Price::amount, d("0.015"))
                .set(Price::tax, None),
            Price::new()
                .set(Price::amount, d("0.025"))
                .set(Price::tax, None),
        ])
        .run()
        .on(&db)
        .await
        .unwrap();
        let rows = Price::filter(Price::amount.in_list([d("0.02"), d("0.03")]))
            .count()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows, 2);
    }
}
