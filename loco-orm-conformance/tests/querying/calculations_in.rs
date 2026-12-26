//! `calculations_test.rb` (unit IN, D768): `from` with a source text of the program's own.

use loco_orm_conformance::ar::assoc::q3::OrderedEdge;
use loco_orm_conformance::prelude::*;

/// `CalculationsTest` loads no `edges` fixture: `Edge.count(:all)` is 0 in the oracle's run.
const FIXTURES: &[&str] = &[];

/// `Edge.from("edges /*! USE INDEX(unique_edge_index) */")`: the hint is a comment on
/// PostgreSQL and SQLite, and the text is written after `FROM` as it is.
#[tokio::test]
async fn calculations__test_from_option_with_specified_index() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let hinted = || OrderedEdge::query().from_raw("edges /*! USE INDEX(unique_edge_index) */");
    let (counts, sql) = Box::pin(capture(async {
        let all = OrderedEdge::query().count().on(&tx).await?;
        let hinted_all = hinted().count().on(&tx).await?;
        Ok::<_, loco_orm::Error>((all, hinted_all))
    }))
    .await;
    let counts = counts.unwrap();
    check("L891", &counts.1);
    check_sql("L891", &sql);
    let (counts, sql) = Box::pin(capture(async {
        let all = OrderedEdge::filter(OrderedEdge::sink_id.lt(5))
            .count()
            .on(&tx)
            .await?;
        let hinted_all = hinted()
            .filter(OrderedEdge::sink_id.lt(5))
            .count()
            .on(&tx)
            .await?;
        Ok::<_, loco_orm::Error>((all, hinted_all))
    }))
    .await;
    let counts = counts.unwrap();
    check("L892", &counts.1);
    check_sql("L892", &sql);
}
