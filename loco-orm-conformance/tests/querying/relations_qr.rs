//! `relations_test.rb`: dynamic finders on a relation (D575, were `na(R02)`).
//!
//! `authors.find_by_id_and_name(id, name)` is `Author::query().find_by(cond, db)` over typed columns.

use loco_orm_conformance::ar::assoc::j1::Author;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "posts",
    "taggings",
    "tags",
    "comments",
    "topics",
];

fn silent(values_hold: bool) -> usize {
    if values_hold {
        0
    } else {
        usize::MAX
    }
}

#[tokio::test]
async fn relations__test_dynamic_find_by_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(1, &tx).await.unwrap();
    let found = Author::query()
        .with(Author::taggings)
        .find_by(Author::id.eq(david.id), &tx)
        .await
        .unwrap()
        .unwrap();
    // `assert_no_queries { author.taggings.uniq.sort_by(&:id) }`: preloaded.
    let (ids, reads) = capture(async {
        let mut ids: Vec<_> = found.taggings().iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        ids
    })
    .await;
    check(
        "L796",
        &silent(reads.statements.is_empty() && ids.len() == 2),
    );
    let both = || async {
        Author::query()
            .find_by(
                Cond::all_of([
                    Author::id.eq(david.id).into(),
                    Author::name.eq(david.name.clone()).into(),
                ]),
                &tx,
            )
            .await
            .map(|a| a.unwrap())
    };
    check("L801", &both().await);
    // `find_by_id_and_name!` is the same finder with `required()`.
    check("L802", &both().await);
}

#[tokio::test]
async fn relations__test_dynamic_find_by_attributes_bang() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::query()
        .find_by(Author::id.eq(Id::new(1)), &tx)
        .await
        .required()
        .map(|a| a.name);
    check("L807", &david.ok());
    let missing = Author::query()
        .find_by(
            Cond::all_of([
                Author::id.eq(Id::new(20)).into(),
                Author::name.eq("invalid").into(),
            ]),
            &tx,
        )
        .await
        .required();
    check_err("L809", &missing);
}

#[tokio::test]
async fn relations__test_find_by_id_with_list_of_ar() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::query().first(&tx).await.unwrap().unwrap();
    let found = Author::find_by(Author::id.eq(author.id), &tx).await;
    check("L882", &found);
}
