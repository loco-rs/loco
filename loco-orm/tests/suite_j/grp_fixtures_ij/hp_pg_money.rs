//! Rails `adapters/postgresql/money_test.rb` (bucket pg-money, D1164): the seven rows whose
//! behaviour is a typed one in Rust. The string-cast rows (`money_type_cast`, the regex
//! backtracking one, the `update_all` string and `BigDecimal` variants) are Rails mechanics
//! around loose casting; `Money(Decimal)` is already exact.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::pg::{Money, MoneyOps};
use loco_orm::prelude::*;
use loco_orm::raw;

use super::common;
use common::UpOnly;

#[model(table_name = "postgresql_moneys")]
pub struct PostgresqlMoney {
    pub id: Id<PostgresqlMoney>,
    pub wealth: Option<Money>,
    pub depth: Option<Money>,
}

fn m(s: &str) -> Money {
    Money(s.parse().unwrap())
}

async fn setup(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    raw::execute("SET lc_monetary = 'C'")
        .run()
        .on(&db)
        .await
        .unwrap();
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_table("postgresql_moneys", |t| {
                    t.id();
                    t.money("wealth").null();
                    t.money("depth")
                        .default(Money("150.55".parse().unwrap()))
                        .null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    Some(db)
}

#[tokio::test]
async fn adapters__postgresql__money__test_column() {
    let Some(db) = setup("hp_money_col").await else {
        return;
    };
    let cols = db.schema().columns("postgresql_moneys").await.unwrap();
    let wealth = cols.iter().find(|c| c.name == "wealth").unwrap();
    assert_eq!(wealth.sql_type, "money");
    assert_eq!(wealth.scale, Some(2));
    assert!(!wealth.array);
}

#[tokio::test]
async fn adapters__postgresql__money__test_default() {
    let Some(db) = setup("hp_money_default").await else {
        return;
    };
    let cols = db.schema().columns("postgresql_moneys").await.unwrap();
    let depth = cols.iter().find(|c| c.name == "depth").unwrap();
    let default = format!("{:?}", depth.default);
    assert!(default.contains("150.55"), "{default}");
    let row = PostgresqlMoney::new().create().on(&db).await.unwrap();
    assert_eq!(
        PostgresqlMoney::find(row.id).on(&db).await.unwrap().depth,
        Some(m("150.55"))
    );
}

#[tokio::test]
async fn adapters__postgresql__money__test_money_values() {
    let Some(db) = setup("hp_money_values").await else {
        return;
    };
    raw::execute("INSERT INTO postgresql_moneys (id, wealth) VALUES (1, '567.89'::money)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO postgresql_moneys (id, wealth) VALUES (2, '-567.89'::money)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let first = PostgresqlMoney::find(Id::new(1)).on(&db).await.unwrap();
    let second = PostgresqlMoney::find(Id::new(2)).on(&db).await.unwrap();
    assert_eq!(first.wealth, Some(m("567.89")));
    assert_eq!(second.wealth, Some(m("-567.89")));
}

#[tokio::test]
async fn adapters__postgresql__money__test_sum_with_type_cast() {
    let Some(db) = setup("hp_money_sum").await else {
        return;
    };
    raw::execute("INSERT INTO postgresql_moneys (id, wealth) VALUES (1, '123.45'::money)")
        .run()
        .on(&db)
        .await
        .unwrap();
    // `sum("id * wealth")` with id = 1.
    let total = PostgresqlMoney::query()
        .sum(PostgresqlMoney::wealth.times(1.0f64))
        .on(&db)
        .await
        .unwrap();
    assert_eq!(total, Some(m("123.45")));
}

#[tokio::test]
async fn adapters__postgresql__money__test_pluck_with_type_cast() {
    let Some(db) = setup("hp_money_pluck").await else {
        return;
    };
    raw::execute("INSERT INTO postgresql_moneys (id, wealth) VALUES (1, '123.45'::money)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let rows: Vec<(Option<Money>,)> = PostgresqlMoney::query()
        .select((PostgresqlMoney::wealth.times(1.0f64),))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows, [(Some(m("123.45")),)]);
}

#[tokio::test]
async fn adapters__postgresql__money__test_create_and_update_money() {
    let Some(db) = setup("hp_money_cu").await else {
        return;
    };
    let money = PostgresqlMoney::new()
        .set(PostgresqlMoney::wealth, m("987.65"))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(money.wealth, Some(m("987.65")));
    let money = money
        .change()
        .set(PostgresqlMoney::wealth, m("123.45"))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(money.wealth, Some(m("123.45")));
    assert_eq!(
        PostgresqlMoney::find(money.id)
            .on(&db)
            .await
            .unwrap()
            .wealth,
        Some(m("123.45"))
    );
}

#[tokio::test]
async fn adapters__postgresql__money__test_update_all_with_money_numeric() {
    let Some(db) = setup("hp_money_ua").await else {
        return;
    };
    let money = PostgresqlMoney::new().create().on(&db).await.unwrap();
    PostgresqlMoney::query()
        .all_rows()
        .change()
        .set(PostgresqlMoney::wealth, m("123.45"))
        .update_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        PostgresqlMoney::find(money.id)
            .on(&db)
            .await
            .unwrap()
            .wealth,
        Some(m("123.45"))
    );
}
