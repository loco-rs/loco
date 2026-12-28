//! Unit EA (D575 re-triage): rows once ruled `na(R04)` for an untyped argument ("`joins([])`,
//! `includes(nil)`") that now have a typed form: `()` is the empty join / preload list
//! (`Query::joins(())`, `left_joins(())`, `includes(())`, D61) and joins or loads nothing.

use loco_orm_conformance::ar::assoc::ea::{EaShip, EaShipPart};
use loco_orm_conformance::ar::assoc::{Author as AssocAuthor, Post as AssocPost};
use loco_orm_conformance::ar::ij::Author;
use loco_orm_conformance::oracle::{check_instants, Instants};
use loco_orm_conformance::prelude::*;

const JOIN_FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "essays",
    "posts",
    "comments",
    "ratings",
    "categorizations",
    "people",
];

/// `Author.left_outer_joins({}).to_a` sends no `LEFT OUTER JOIN`.
#[tokio::test]
async fn associations__left_outer_join_association__test_construct_finder_sql_ignores_empty_left_outer_joins_hash(
) {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(Author::query().left_joins(()).all().on(&tx)).await;
    rows.unwrap();
    check(
        "L73",
        &sql.statements
            .iter()
            .all(|s| !s.contains("LEFT OUTER JOIN")),
    );
}

/// `Author.left_outer_joins([]).to_a`: the same, for the empty array.
#[tokio::test]
async fn associations__left_outer_join_association__test_construct_finder_sql_ignores_empty_left_outer_joins_array(
) {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(Author::query().left_joins(()).all().on(&tx)).await;
    rows.unwrap();
    check_sql("L78", &sql);
    check(
        "L78",
        &sql.statements
            .iter()
            .all(|s| !s.contains("LEFT OUTER JOIN")),
    );
}

/// `Author.joins([]).to_sql` has no `JOIN`.
#[tokio::test]
async fn associations__inner_join_association__test_construct_finder_sql_ignores_empty_joins_array()
{
    let cx = Cx::new(JOIN_FIXTURES).await;
    let dialect = cx.db().dialect();
    check_relation_sql("L111", &Sql::of(&Author::query().joins(()), dialect));
}

/// `Author.joins({}).to_sql` has no `JOIN`: an empty hash, like an empty array, is the empty
/// join list `()` (D3510).
#[tokio::test]
async fn associations__inner_join_association__test_construct_finder_sql_ignores_empty_joins_hash()
{
    let cx = Cx::new(JOIN_FIXTURES).await;
    let dialect = cx.db().dialect();
    check_relation_sql("L106", &Sql::of(&Author::query().joins(()), dialect));
}

/// `Author.includes(nil)`, `includes([:posts, nil])`, `includes(posts: nil)`: `()` loads
/// nothing, so the first is one statement and the others load only the posts. An include with nothing nested is
/// `posts: nil`: it has no other spelling.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_nil_associations(
) {
    let cx = Cx::new(&["authors", "author_addresses", "posts"]).await;
    let tx = cx.tx().await;
    let authors = AssocAuthor::query()
        .includes(())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L82", &authors.len());
    let authors = AssocAuthor::query()
        .includes(AssocAuthor::posts)
        .includes(())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L85", &authors.len());
    let authors = AssocAuthor::query()
        .includes(AssocAuthor::posts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L88", &authors.len());
    let _ = AssocPost::query();
}

/// `ship.parts << part` inside `travel(1.second)` re-stamps the part's `updated_at`.
#[tokio::test]
async fn associations__has_many_associations__test_add_record_to_collection_should_change_its_updated_at(
) {
    let cx = Cx::travelling(&[]).await;
    let tx = cx.tx().await;
    let ship = EaShip::new()
        .set(EaShip::name, "dauntless")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let part = EaShipPart::new()
        .set(EaShipPart::name, "cockpit")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let updated_at = part.updated_at;
    cx.travel(chrono::Duration::seconds(1));
    let part = ship.assoc(EaShip::parts).push(&part).on(&tx).await.unwrap();
    check(
        "L197",
        &EaShip::find(part.ship_id.unwrap()).on(&tx).await.unwrap(),
    );
    check_instants(
        "L198",
        Instants::NotEqual,
        part.updated_at.unwrap(),
        updated_at.unwrap(),
    );
}

/// `ship.parts.clear` nulls the foreign key with one `UPDATE` that leaves `updated_at` alone.
#[tokio::test]
async fn associations__has_many_associations__test_clear_collection_should_not_change_updated_at() {
    let cx = Cx::travelling(&[]).await;
    let tx = cx.tx().await;
    let ship = EaShip::new()
        .set(EaShip::name, "dauntless")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let part = EaShipPart::new()
        .set(EaShipPart::name, "cockpit")
        .set(EaShipPart::ship_id, ship.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    cx.travel(chrono::Duration::seconds(1));
    ship.assoc(EaShip::parts).clear().on(&tx).await.unwrap();
    let reloaded = part.reload().on(&tx).await.unwrap();
    check("L210", &reloaded.ship_id);
    check("L211", &(reloaded.updated_at == part.updated_at));
}
