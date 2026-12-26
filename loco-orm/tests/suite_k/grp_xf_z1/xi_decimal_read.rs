//! A decimal read through a projection takes the column's scale: Rails casts a plucked value with the column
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
        raw::execute(s).run().on(db).await?;
    }
    Line::new()
        .set(Line::price, d("19.99"))
        .create()
        .on(db)
        .await?;
    Line::new()
        .set(Line::price, d("1.5"))
        .create()
        .on(db)
        .await?;
    // An expression writes more digits than the scale; PostgreSQL's numeric(8, 2) rounds them, SQLite keeps them.
    Line::filter(Line::id.eq(Id::new(1)))
        .change()
        .set(Line::price, Line::price + d("0.005"))
        .update_all()
        .on(db)
        .await?;
    let plucked: Vec<Option<Decimal>> = Line::query()
        .order(Line::id)
        .select(Line::price)
        .all()
        .on(db)
        .await?;
    let expected = if sqlite { d("19.99") } else { d("20.00") };
    assert_eq!(plucked, [Some(expected), Some(d("1.5"))]);
    let grouped: Vec<(Option<Decimal>, i64)> = Line::query()
        .group(Line::price)
        .select((Line::price, count()))
        .order(Line::price)
        .all()
        .on(db)
        .await?;
    assert_eq!(grouped, [(Some(d("1.5")), 1), (Some(expected), 1)]);
    if sqlite {
        drift(db).await?;
    }

    // A `numeric(28, 10)` is exact (PostgreSQL); SQLite has only a float for it and refuses the value.
    let wide = Line::new()
        .set(Line::price, d("1"))
        .set(Line::wide, d("1234567890123456.1234567891"))
        .create()
        .on(db)
        .await;
    if sqlite {
        assert!(
            matches!(&wide, Err(Error::UnstorableValue { column: Some(c), .. }) if c == "wide"),
            "{wide:?}"
        );
        // An integral value is kept as an INTEGER, not cut to a float's 16 digits.
        let whole = Line::new()
            .set(Line::price, d("1"))
            .set(Line::wide, d("123456789012345678"))
            .create()
            .on(db)
            .await?;
        assert_eq!(
            Line::find(whole.id).on(db).await?.wide,
            Some(d("123456789012345678"))
        );
    } else {
        let read = Line::find(wide?.id).on(db).await?;
        assert_eq!(read.wide, Some(d("1234567890123456.1234567891")));
        // 17 significant digits did not come from a float: PostgreSQL's exact numeric is kept as stored.
        let w = Line::new()
            .set(Line::price, d("1"))
            .set(Line::wide, d("1234567.1234567891"))
            .create()
            .on(db)
            .await?;
        assert_eq!(
            Line::find(w.id).on(db).await?.wide,
            Some(d("1234567.1234567891"))
        );
        assert_eq!(
            Line::query().maximum(Line::wide).on(db).await?,
            Some(d("1234567890123456.1234567891"))
        );
    }
    // An `f32` field reads a `double precision` column (Rails' `t.float`) narrowed.
    let f = Line::new()
        .set(Line::price, d("2"))
        .set(Line::single, 0.5f32)
        .create()
        .on(db)
        .await?;
    assert_eq!(Line::find(f.id).on(db).await?.single, Some(0.5f32));

    // `numericality(greater_than = Decimal::ZERO)` on a decimal column. The message has
    // the bound as a decimal, `0.0`, as in Rails.
    assert!(Line::new().set(Line::price, d("0.01")).validate().is_ok());
    let Err(e) = Line::new().set(Line::price, d("0")).validate() else {
        panic!("zero is not greater than zero")
    };
    assert_eq!(e.full_messages(), ["Price must be greater than 0.0"]);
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
    raw::execute("DROP TABLE xi_decimal_lines")
        .run()
        .on(&db)
        .await?;
    Ok(())
}

/// A float that drifted off the scale within 16 digits (`19.99 + 1e-14` is `19.99000000000001`) reads back at the scale, as
/// Rails reads it: equal to `19.99` after a read, and one key in a distinct or grouped read, a max and a filter on it.
async fn drift(db: &Db) -> Result<()> {
    raw::execute("DELETE FROM xi_decimal_lines")
        .run()
        .on(db)
        .await?;
    raw::execute("INSERT INTO xi_decimal_lines (id, price) VALUES (10, 19.99), (11, 19.99 + 1e-14), (12, 2.5 - 1e-14)")
        .run().on(db)
        .await?;
    let drifted = Line::find(Id::new(11)).on(db).await?;
    assert_eq!(drifted.price, Some(d("19.99")));
    assert_eq!(drifted.price, Line::find(Id::new(10)).on(db).await?.price);
    let plucked: Vec<Option<Decimal>> = Line::query()
        .order(Line::id)
        .select(Line::price)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        plucked,
        [Some(d("19.99")), Some(d("19.99")), Some(d("2.5"))]
    );
    let grouped: Vec<(Option<Decimal>, i64)> = Line::query()
        .group(Line::price)
        .select((Line::price, count()))
        .order(Line::price)
        .all()
        .on(db)
        .await?;
    let mut keys: Vec<Option<Decimal>> = grouped.iter().map(|(k, _)| *k).collect();
    keys.dedup();
    assert_eq!(keys, [Some(d("2.5")), Some(d("19.99"))]);
    // As ActiveRecord 8.1: `distinct` compares the stored floats, so 19.99 comes twice; a grouped calculation merges the keys
    // after the read and the last group in the SQL order wins (`group(:price).order(..).maximum(:id)`).
    let distinct = Line::query()
        .distinct()
        .order(Line::price)
        .pluck(Line::price)
        .on(db)
        .await?;
    assert_eq!(
        distinct,
        [Some(d("2.5")), Some(d("19.99")), Some(d("19.99"))]
    );
    let n = Line::query()
        .group(Line::price)
        .order(Line::price)
        .count()
        .on(db)
        .await?;
    assert_eq!((n.len(), n[&Some(d("19.99"))]), (2, 1));
    let by = |o| {
        Line::query()
            .group(Line::price)
            .order(o)
            .maximum(Line::id)
            .on(db)
    };
    assert_eq!(
        by(Line::price.asc()).await?[&Some(d("19.99"))],
        Some(Id::new(11))
    );
    assert_eq!(
        by(Line::price.desc()).await?[&Some(d("19.99"))],
        Some(Id::new(10))
    );
    let max = Line::query().maximum(Line::price).on(db).await?;
    assert_eq!(max, Some(d("19.99")));
    let min = Line::query().minimum(Line::price).on(db).await?;
    assert_eq!(min, Some(d("2.5")));
    let by_id = Line::query()
        .group(Line::id)
        .maximum(Line::price)
        .on(db)
        .await?;
    assert_eq!(by_id.get(&Id::new(11)), Some(&Some(d("19.99"))));
    let by_id = Line::query()
        .group(Line::id)
        .minimum(Line::price)
        .on(db)
        .await?;
    assert_eq!(by_id.get(&Id::new(12)), Some(&Some(d("2.5"))));
    // Rails binds the read maximum as a float: `where(price: maximum(:price))` matches the row stored as exactly 19.99.
    assert_eq!(
        Line::filter(Line::price.eq(max.unwrap()))
            .count()
            .on(db)
            .await?,
        1
    );
    Ok(())
}

/// A sum on a decimal column is cast with the column type, as Rails casts a calculation (`type_cast_calculated_value`): on
/// SQLite the float sum goes through the float cast, so `9.99 * 3` in a `decimal(3, 2)` reads `30.0` and `12.25` reads `12.2`
/// (`BigDecimal(12.25, 3)` takes the tie to even). The expected values are `ActiveRecord` 8.1's output on the same rows.
#[model(table_name = "xi_decimal_sums")]
pub struct Tally {
    pub id: Id<Tally>,
    pub g: i64,
    #[column(decimal(3, 2))]
    pub small: Option<Decimal>,
    #[column(decimal(8, 2))]
    pub price: Option<Decimal>,
    #[column(decimal(18, 8))]
    pub rate: Option<Decimal>,
}

#[tokio::test]
async fn sqlite_sums() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    let db = &db;
    raw::execute("CREATE TABLE xi_decimal_sums (id INTEGER PRIMARY KEY AUTOINCREMENT, g INTEGER NOT NULL, small DECIMAL(3,2), price DECIMAL(8,2), rate DECIMAL(18,8))").run().on(db).await?;
    raw::execute(
        "INSERT INTO xi_decimal_sums (g, small, price, rate) VALUES \
         (1, 9.99, 0.1, 1.23456789), (1, 9.99, 0.1, 0.00000001), (1, 9.99, 0.1, 2.5), \
         (2, 10, 999999.99, 0.33333333), (2, 2.25, 999999.99, 0.33333333), (2, NULL, 0.07, 0.33333334), \
         (3, 1.05, 5.55, 12345678.12345678), (3, 1.0, 5.55, 0.1), (3, NULL, 5.55, 0.2)",
    )
    .run().on(db)
    .await?;
    macro_rules! sums {
        ($col:expr, [$all:literal, $distinct:literal, $g1:literal, $g2:literal, $g3:literal]) => {
            assert_eq!(Tally::sum($col).on(db).await?, Some(d($all)));
            assert_eq!(
                Tally::query().distinct().sum($col).on(db).await?,
                Some(d($distinct))
            );
            let groups = Tally::query().group(Tally::g).sum($col).on(db).await?;
            assert_eq!(
                [groups[&1], groups[&2], groups[&3]],
                [Some(d($g1)), Some(d($g2)), Some(d($g3))]
            );
        };
    }
    sums!(Tally::small, ["44.3", "24.3", "30.0", "12.2", "2.05"]);
    sums!(
        Tally::price,
        ["2000017.0", "1000005.7", "0.3", "2000000.0", "16.65"]
    );
    sums!(
        Tally::rate,
        [
            "12345683.15802468",
            "12345682.82469135",
            "3.7345679",
            "1.0",
            "12345678.42345678"
        ]
    );
    // Rails sums no rows to zero.
    assert_eq!(
        Tally::filter(Tally::g.eq(9))
            .sum(Tally::small)
            .on(db)
            .await?,
        Some(Decimal::ZERO)
    );
    Ok(())
}

/// PostgreSQL sums a `numeric` exactly and Rails does not cut a `BigDecimal` to the precision: `9.99 * 3` stays `29.97`.
#[tokio::test]
async fn postgres_sums() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS xi_decimal_sums")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE xi_decimal_sums (id bigserial PRIMARY KEY, g bigint NOT NULL, small numeric(3,2), price numeric(8,2), rate numeric(18,8))").run().on(&db).await?;
    raw::execute("INSERT INTO xi_decimal_sums (g, small) VALUES (1, 9.99), (1, 9.99), (1, 9.99)")
        .run()
        .on(&db)
        .await?;
    assert_eq!(Tally::sum(Tally::small).on(&db).await?, Some(d("29.97")));
    let groups = Tally::query()
        .group(Tally::g)
        .sum(Tally::small)
        .on(&db)
        .await?;
    assert_eq!(groups[&1], Some(d("29.97")));
    raw::execute("DROP TABLE xi_decimal_sums")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
