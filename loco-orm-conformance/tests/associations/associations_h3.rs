//! `associations_test.rb` `WithAnnotationsTest` (unit H3, D166): an association whose scope is
//! `annotate("..")` writes `/* .. */` into the statements that read it; the plain twin writes no
//! comment. Only the annotated statement is compared with `check_sql`: the others are plain
//! reads whose SQL other ports already compare (Rails' `.*` against the column list). `pirate.parrot` is `pirate.related(SpacePirate::parrot)` (a `limit(1).all` where Rails
//! sends no order), `pirate.parrots.first` is `related(..).first`.
use loco_orm_conformance::ar::assoc::h3::*;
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
    let (pirate, _) = Box::pin(capture(async {
        SpacePirate::query()
            .filter(SpacePirate::parrot_id.is_not_null())
            .first()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    let pirate = pirate.unwrap();
    check("L1676", &pirate);
    let (_, plain) = capture(pirate.related(SpacePirate::parrot).limit(1).all().on(&tx)).await;
    check("L1681", &!plain.statements.is_empty());
    check("L1682", &comment_free(&plain));
    let (_, noted) = capture(
        pirate
            .related(SpacePirate::parrot_with_annotation)
            .limit(1)
            .all()
            .on(&tx),
    )
    .await;
    check_sql("L1684", &noted);
}

#[tokio::test]
async fn associations__test_has_and_belongs_to_many_with_annotation_includes_a_query_comment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(SpacePirate::query().first().on(&tx)).await;
    let pirate = pirate.unwrap().unwrap();
    check("L1691", &pirate);
    let (_, plain) = capture(pirate.related(SpacePirate::parrots).first().on(&tx)).await;
    check("L1696", &!plain.statements.is_empty());
    check("L1697", &comment_free(&plain));
    let (_, noted) = capture(
        pirate
            .related(SpacePirate::parrots_with_annotation)
            .first()
            .on(&tx),
    )
    .await;
    check_sql("L1699", &noted);
}

#[tokio::test]
async fn associations__test_has_one_with_annotation_includes_a_query_comment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(SpacePirate::query().first().on(&tx)).await;
    let pirate = pirate.unwrap().unwrap();
    check("L1706", &pirate);
    let (_, plain) = capture(pirate.related(SpacePirate::ship).limit(1).all().on(&tx)).await;
    check("L1711", &!plain.statements.is_empty());
    check("L1712", &comment_free(&plain));
    let (_, noted) = capture(
        pirate
            .related(SpacePirate::ship_with_annotation)
            .limit(1)
            .all()
            .on(&tx),
    )
    .await;
    check_sql("L1714", &noted);
}

#[tokio::test]
async fn associations__test_has_many_with_annotation_includes_a_query_comment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(SpacePirate::query().first().on(&tx)).await;
    let pirate = pirate.unwrap().unwrap();
    check("L1721", &pirate);
    let (_, plain) = capture(pirate.related(SpacePirate::birds).first().on(&tx)).await;
    check("L1726", &!plain.statements.is_empty());
    check("L1727", &comment_free(&plain));
    let (_, noted) = capture(
        pirate
            .related(SpacePirate::birds_with_annotation)
            .first()
            .on(&tx),
    )
    .await;
    check_sql("L1729", &noted);
}

#[tokio::test]
async fn associations__test_has_many_through_with_annotation_includes_a_query_comment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(SpacePirate::query().first().on(&tx)).await;
    let pirate = pirate.unwrap().unwrap();
    check("L1736", &pirate);
    let (_, plain) = capture(
        pirate
            .related(SpacePirate::treasure_estimates)
            .first()
            .on(&tx),
    )
    .await;
    check("L1741", &!plain.statements.is_empty());
    check("L1742", &comment_free(&plain));
    let (_, noted) = capture(
        pirate
            .related(SpacePirate::treasure_estimates_with_annotation)
            .first()
            .on(&tx),
    )
    .await;
    check_sql("L1744", &noted);
}

#[tokio::test]
async fn associations__test_has_many_through_with_annotation_includes_a_query_comment_when_eager_loading(
) {
    // Rails reads a through preload hop by hop: the scope's comment on the `treasures` read, and
    // no `price_estimates` read when there are no treasures (D542).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = capture(SpacePirate::query().first().on(&tx)).await;
    let pirate = pirate.unwrap().unwrap();
    check("L1751", &pirate);
    let (_, plain) = capture(
        pirate
            .related(SpacePirate::treasure_estimates)
            .first()
            .on(&tx),
    )
    .await;
    check("L1756", &!plain.statements.is_empty());
    check("L1757", &comment_free(&plain));
    let (_, loaded) = Box::pin(capture(
        SpacePirate::query()
            .includes(SpacePirate::treasure_estimates_with_annotation)
            .includes(SpacePirate::treasures)
            .first()
            .on(&tx),
    ))
    .await;
    check_sql("L1759", &loaded);
}
