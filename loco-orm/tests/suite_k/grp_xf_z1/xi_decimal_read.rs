//! A decimal read through a projection takes the column's scale (D2804, corpus app `decimalx`): Rails casts a plucked value with the column
//! type, so a `decimal(8, 2)` holding `19.995` (SQLite keeps what an expression wrote) reads as `19.99`. `numericality` takes a `Decimal` column.
//! SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::expr::count;
use loco_orm::prelude::*;
use loco_orm::raw;
use rust_decimal::Decimal;

#[model(table_name = "xi_decimal_lines")]
pub struct Line {
    pub id: Id<Line>,
    #[column(decimal(8, 2))]
    #[validate(numericality(greater_than = Decimal::ZERO, allow_nil))]
    pub price: Option<Decimal>,
    #[column(decimal(28, 10))]
    pub wide: Option<Decimal>,
    pub single: Option<f32>,
}

fn d(s: &str) -> Decimal {
    Decimal::from_str_exact(s).unwrap()
}

async fn run(db: &Db, ddl: &[&str], sqlite: bool) -> Result<()> {
    for s in ddl {
        raw::execute(s).run(db).await?;
    }
    Line::new().set(Line::price, d("19.99")).create(db).await?;
    Line::new().set(Line::price, d("1.5")).create(db).await?;
    // An expression writes more digits than the scale; PostgreSQL's numeric(8, 2) rounds them, SQLite keeps them.
    Line::filter(Line::id.eq(Id::new(1)))
        .change()
        .set(Line::price, Line::price + d("0.005"))
        .update_all(db)
        .await?;
    let plucked: Vec<Option<Decimal>> = Line::query()
        .order(Line::id)
        .select(Line::price)
        .all(db)
        .await?;
    let expected = if sqlite { d("19.99") } else { d("20.00") };
    assert_eq!(plucked, [Some(expected), Some(d("1.5"))]);
    let grouped: Vec<(Option<Decimal>, i64)> = Line::query()
        .group(Line::price)
        .select((Line::price, count()))
        .order(Line::price)
        .all(db)
        .await?;
    assert_eq!(grouped, [(Some(d("1.5")), 1), (Some(expected), 1)]);

    // A `numeric(28, 10)` is exact (PostgreSQL), and SQLite keeps an integral value as an INTEGER: neither is cut to a float's 16 digits.
    let big = Line::new()
        .set(Line::price, d("1"))
        .set(Line::wide, d("1234567890123456.1234567891"))
        .create(db)
        .await?;
    let read = Line::find(big.id, db).await?;
    assert!(read.wide.is_some());
    if !sqlite {
        assert_eq!(read.wide, Some(d("1234567890123456.1234567891")));
    }
    // An `f32` field reads a `double precision` column (Rails' `t.float`) narrowed.
    let f = Line::new()
        .set(Line::price, d("2"))
        .set(Line::single, 0.5f32)
        .create(db)
        .await?;
    assert_eq!(Line::find(f.id, db).await?.single, Some(0.5f32));

    // `numericality(greater_than = Decimal::ZERO)` on a decimal column.
    assert!(Line::new().set(Line::price, d("0.01")).validate().is_ok());
    let Err(e) = Line::new().set(Line::price, d("0")).validate() else {
        panic!("zero is not greater than zero")
    };
    assert_eq!(e.full_messages(), ["Price must be greater than 0"]);
    assert!(Line::new()
        .set(Line::price, None::<Decimal>)
        .validate()
        .is_ok());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &["CREATE TABLE xi_decimal_lines (id INTEGER PRIMARY KEY AUTOINCREMENT, price DECIMAL(8,2), wide DECIMAL(28,10), single DOUBLE)"], true).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_decimal_read: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_decimal_lines",
            "CREATE TABLE xi_decimal_lines (id bigserial PRIMARY KEY, price numeric(8,2), wide numeric(28,10), single double precision)",
        ],
        false,
    )
    .await?;
    raw::execute("DROP TABLE xi_decimal_lines").run(&db).await?;
    Ok(())
}
