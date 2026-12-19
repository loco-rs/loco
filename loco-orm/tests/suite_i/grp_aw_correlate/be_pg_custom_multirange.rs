//! A multirange over a user-defined range type (Rails `test_custom_range_values` family): the
//! server merges overlapping ranges, a write is parameterised, and an update reads back. The
//! range type itself is D1615's `CustomRangeType`. The live run needs `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::ops::Bound;

use loco_orm::pg::{CustomRange, CustomRangeType, PgMultirange, PgRange};
use loco_orm::prelude::*;
use loco_orm::raw;

pub struct Words;
impl CustomRangeType for Words {
    const NAME: &'static str = "be_wordrange";
    const MULTI_NAME: &'static str = "be_wordmultirange";
    type Subtype = String;
}

#[model(table_name = "be_word_ranges")]
pub struct Row {
    pub id: Id<Row>,
    pub words: Option<PgMultirange<CustomRange<Words>>>,
    pub spans: Option<Vec<PgRange<CustomRange<Words>>>>,
}

fn w(x: &str) -> CustomRange<Words> {
    CustomRange(x.to_owned())
}
fn span(lo: &str, hi: &str) -> PgRange<CustomRange<Words>> {
    PgRange::new(Bound::Included(w(lo)), Bound::Excluded(w(hi)))
}

#[tokio::test]
async fn merges_and_round_trips() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("be_pg_custom_multirange: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for sql in [
        "DROP TABLE IF EXISTS be_word_ranges",
        "DROP TYPE IF EXISTS be_wordrange CASCADE",
        r#"CREATE TYPE be_wordrange AS RANGE (subtype = varchar, collation = "C", multirange_type_name = be_wordmultirange)"#,
        "CREATE TABLE be_word_ranges (id bigserial PRIMARY KEY, words be_wordmultirange, spans be_wordrange[])",
    ] {
        raw::execute(sql).run().on(&db).await?;
    }
    // `[m,p) [a,c) [b,d)` is stored as `[a,d) [m,p)`.
    let made = Row::new()
        .set(
            Row::words,
            PgMultirange::new(vec![span("m", "p"), span("a", "c"), span("b", "d")]),
        )
        .create()
        .on(&db)
        .await?;
    let got = Row::find(made.id).on(&db).await?.words.unwrap();
    assert_eq!(got.ranges(), &[span("a", "d"), span("m", "p")]);
    // An array of the custom range type keeps its members, in order, empty ones included.
    let made = Row::new()
        .set(
            Row::spans,
            vec![span("m", "p"), PgRange::empty(), span("a", "c")],
        )
        .create()
        .on(&db)
        .await?;
    let got = Row::find(made.id).on(&db).await?.spans.unwrap();
    assert_eq!(got, vec![span("m", "p"), PgRange::empty(), span("a", "c")]);
    Ok(())
}
