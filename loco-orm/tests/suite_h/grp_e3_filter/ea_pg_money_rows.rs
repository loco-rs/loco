//! `money` rows of Rails' `postgresql/money_test.rb` (D1956): the column's kind and default,
//! signed values, create/update, `update_all`, and `SUM`/`pluck` of an expression over a money
//! column. Rows about string coercion (`type.cast("12.345.678,12")` and the regex-backtracking
//! guard) have no typed form: `Money` only holds a `Decimal`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::Money;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::reflect::PgKind;

#[model(table_name = "ea22_moneys")]
pub struct Wallet {
    pub id: Id<Wallet>,
    pub wealth: Option<Money>,
    pub depth: Option<Money>,
}

fn m(s: &str) -> Money {
    Money(s.parse().unwrap())
}

#[tokio::test]
async fn money_rows() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pg_money_rows: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS ea22_moneys")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE ea22_moneys (id bigserial PRIMARY KEY, wealth money, \
         depth money DEFAULT '150.55')",
    )
    .run()
    .on(&db)
    .await?;

    // test_column
    let cols = db.schema().columns("ea22_moneys").await?;
    let w = cols.iter().find(|c| c.name == "wealth").unwrap();
    assert_eq!(w.pg_kind(), Some(PgKind::Money));
    assert_eq!(w.sql_type, "money");
    assert!(!w.array);

    // test_default: the database's default, read back from a row created without it.
    let d = Wallet::new().create().on(&db).await?;
    assert_eq!(Wallet::find(d.id).on(&db).await?.depth, Some(m("150.55")));

    // test_money_values: signed values.
    raw::execute("INSERT INTO ea22_moneys (id, wealth) VALUES (101, '567.89'::money), (102, '-567.89'::money)")
        .run().on(&db)
        .await?;
    assert_eq!(Wallet::find(101).on(&db).await?.wealth, Some(m("567.89")));
    assert_eq!(Wallet::find(102).on(&db).await?.wealth, Some(m("-567.89")));

    // test_sum_with_type_cast / test_pluck_with_type_cast: `id * wealth`.
    raw::execute("DELETE FROM ea22_moneys")
        .run()
        .on(&db)
        .await?;
    raw::execute("INSERT INTO ea22_moneys (id, wealth) VALUES (1, '123.45'::money)")
        .run()
        .on(&db)
        .await?;
    let sum = raw::query::<(Money,)>("SELECT SUM(id * wealth) FROM ea22_moneys")
        .one()
        .on(&db)
        .await?;
    assert_eq!(sum.0, m("123.45"));
    let plucked = raw::query::<(Money,)>("SELECT id * wealth FROM ea22_moneys")
        .all()
        .on(&db)
        .await?;
    assert_eq!(
        plucked.into_iter().map(|r| r.0).collect::<Vec<_>>(),
        [m("123.45")]
    );

    // test_create_and_update_money
    let row = Wallet::new()
        .set(Wallet::wealth, m("987.65"))
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        Wallet::find(row.id).on(&db).await?.wealth,
        Some(m("987.65"))
    );
    let id = row.id;
    row.change()
        .set(Wallet::wealth, m("123.45"))
        .update()
        .on(&db)
        .await?;
    assert_eq!(Wallet::find(id).on(&db).await?.wealth, Some(m("123.45")));

    // test_update_all_with_money_{string,big_decimal,numeric}: one typed form, a money value.
    for v in ["987.65", "123.45", "0.01"] {
        let n = Wallet::query()
            .filter(Wallet::wealth.is_not_null())
            .change()
            .set(Wallet::wealth, m(v))
            .update_all()
            .on(&db)
            .await?;
        assert!(n >= 1);
        assert!(Wallet::query()
            .all()
            .on(&db)
            .await?
            .iter()
            .all(|w| w.wealth == Some(m(v))));
    }
    Ok(())
}
