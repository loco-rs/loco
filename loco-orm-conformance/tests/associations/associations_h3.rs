//! `associations_test.rb` `WithAnnotationsTest` (unit H3, D166): an association whose scope is
//! `annotate("..")` writes `/* .. */` into the statements that read it; the plain twin writes no
//! comment. Only the annotated statement is compared with `check_sql`: the others are plain
//! reads whose SQL other ports already compare (Rails' `.*` against the column list). `pirate.parrot` is `pirate.related(SpacePirate::parrot)` (a `limit(1).all` where Rails
//! sends no order), `pirate.parrots.first` is `related(..).first`.
use loco_orm_conformance::ar::assoc::h3::*;
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

/// `fixtures :pirates, :parrots, :parrots_pirates, :pirates, :treasures`
/// (`associations_test.rb:1658`; `parrots_pirates` is a keyless join with no fixture file here,
/// and the rows' values are not asserted, only the statements).
const FIXTURES: &[&str] = &["pirates", "parrots", "treasures", "price_estimates"];

/// `log.select { |query| query.match?(%r{/\*}) }.empty?`.
fn comment_free(sql: &Sql) -> bool {
    sql.statements.iter().all(|s| !s.contains("/*"))
}

#[tokio::test]
async fn associations__test_belongs_to_with_annotation_includes_a_query_comment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(async {
        SpacePirate::query()
            .filter(SpacePirate::parrot_id.is_not_null())
            .first(&tx)
            .await
            .unwrap()
    })
    .await;
    let pirate = pirate.unwrap();
    check("L1676", &pirate);
    let (_, plain) = capture(pirate.related(SpacePirate::parrot).limit(1).all(&tx)).await;
    check("L1681", &!plain.statements.is_empty());
    check("L1682", &comment_free(&plain));
    let (_, noted) = capture(
        pirate
            .related(SpacePirate::parrot_with_annotation)
            .limit(1)
            .all(&tx),
    )
    .await;
    check_sql("L1684", &noted);
}

#[tokio::test]
async fn associations__test_has_and_belongs_to_many_with_annotation_includes_a_query_comment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(SpacePirate::query().first(&tx)).await;
    let pirate = pirate.unwrap().unwrap();
    check("L1691", &pirate);
    let (_, plain) = capture(pirate.related(SpacePirate::parrots).first(&tx)).await;
    check("L1696", &!plain.statements.is_empty());
    check("L1697", &comment_free(&plain));
    let (_, noted) = capture(
        pirate
            .related(SpacePirate::parrots_with_annotation)
            .first(&tx),
    )
    .await;
    check_sql("L1699", &noted);
}

#[tokio::test]
async fn associations__test_has_one_with_annotation_includes_a_query_comment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(SpacePirate::query().first(&tx)).await;
    let pirate = pirate.unwrap().unwrap();
    check("L1706", &pirate);
    let (_, plain) = capture(pirate.related(SpacePirate::ship).limit(1).all(&tx)).await;
    check("L1711", &!plain.statements.is_empty());
    check("L1712", &comment_free(&plain));
    let (_, noted) = capture(
        pirate
            .related(SpacePirate::ship_with_annotation)
            .limit(1)
            .all(&tx),
    )
    .await;
    check_sql("L1714", &noted);
}

#[tokio::test]
async fn associations__test_has_many_with_annotation_includes_a_query_comment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(SpacePirate::query().first(&tx)).await;
    let pirate = pirate.unwrap().unwrap();
    check("L1721", &pirate);
    let (_, plain) = capture(pirate.related(SpacePirate::birds).first(&tx)).await;
    check("L1726", &!plain.statements.is_empty());
    check("L1727", &comment_free(&plain));
    let (_, noted) = capture(
        pirate
            .related(SpacePirate::birds_with_annotation)
            .first(&tx),
    )
    .await;
    check_sql("L1729", &noted);
}

#[tokio::test]
async fn associations__test_has_many_through_with_annotation_includes_a_query_comment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(SpacePirate::query().first(&tx)).await;
    let pirate = pirate.unwrap().unwrap();
    check("L1736", &pirate);
    let (_, plain) = capture(pirate.related(SpacePirate::treasure_estimates).first(&tx)).await;
    check("L1741", &!plain.statements.is_empty());
    check("L1742", &comment_free(&plain));
    let (_, noted) = capture(
        pirate
            .related(SpacePirate::treasure_estimates_with_annotation)
            .first(&tx),
    )
    .await;
    check_sql("L1744", &noted);
}

#[tokio::test]
async fn associations__test_has_many_through_with_annotation_includes_a_query_comment_when_eager_loading(
) {
    // Rails reads a through preload hop by hop (the scope's comment on the `treasures` read, no
    // `price_estimates` read when there are no treasures); loco-orm reads the target through one
    // join keyed by `IN (..)`.
    if known_gap(OracleDialect::Sqlite, "through-annotation-sql")
        || known_gap(OracleDialect::Postgres, "through-annotation-sql")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(SpacePirate::query().first(&tx)).await;
    let pirate = pirate.unwrap().unwrap();
    check("L1751", &pirate);
    let (_, plain) = capture(pirate.related(SpacePirate::treasure_estimates).first(&tx)).await;
    check("L1756", &!plain.statements.is_empty());
    check("L1757", &comment_free(&plain));
    let (_, loaded) = capture(
        SpacePirate::query()
            .with(SpacePirate::treasure_estimates_with_annotation)
            .with(SpacePirate::treasures)
            .first(&tx),
    )
    .await;
    check_sql("L1759", &loaded);
}
