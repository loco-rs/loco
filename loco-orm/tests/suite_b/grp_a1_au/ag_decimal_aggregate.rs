//! D866: a `Decimal` compared against a numeric aggregate on SQLite. A text bind is only
//! coerced by a column's affinity, never against `SUM(..)`, so `HAVING SUM(x) <> 0` was true
//! for every group.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::expr::sum;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ag_dec_lines")]
pub struct Line {
    pub id: Id<Line>,
    pub grp: i64,
    pub amount: Decimal,
}

#[tokio::test]
async fn having_sum_compares_numerically() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute(
        "CREATE TABLE ag_dec_lines (id INTEGER PRIMARY KEY AUTOINCREMENT, grp INTEGER NOT NULL, \
         amount NUMERIC NOT NULL)",
    )
    .run()
    .on(&db)
    .await?;
    for (grp, amount) in [
        (1, "682.48"),
        (1, "-682.48"),
        (2, "10.0000"),
        (2, "5.5"),
        (3, "0"),
    ] {
        Line::new()
            .set(Line::grp, grp)
            .set(Line::amount, amount.parse::<Decimal>().unwrap())
            .create()
            .on(&db)
            .await?;
    }
    let off: Vec<i64> = Line::query()
        .group(Line::grp)
        .having(sum(Line::amount).ne(Decimal::ZERO))
        .select(Line::grp)
        .order(Line::grp)
        .all()
        .on(&db)
        .await?;
    assert_eq!(off, vec![2]);
    let equal: Vec<i64> = Line::query()
        .group(Line::grp)
        .having(sum(Line::amount).eq("15.5".parse::<Decimal>().unwrap()))
        .select(Line::grp)
        .all()
        .on(&db)
        .await?;
    assert_eq!(equal, vec![2]);
    Ok(())
}
