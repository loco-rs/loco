//! Locking rows of unit HB (D218) and NQ (D264) that read a habtm destroy.
#![allow(non_snake_case)]
use loco_orm::raw;
use loco_orm_conformance::ar::assoc::h1::select_all;
use loco_orm_conformance::ar::assoc::nq::{NqTreasure, RichPerson};
use loco_orm_conformance::prelude::*;

/// `RichPerson.create!(first_name: "Jon")` with a treasure through the habtm proxy; destroying the
/// person removes the join rows (L571).
#[tokio::test]
async fn locking__test_removing_has_and_belongs_to_many_associations_upon_destroy() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // Rails' person is the fourth of the run: its id is in the recorded statements.
    let person = RichPerson::new()
        .set(RichPerson::id, Id::<RichPerson>::new(4))
        .set(RichPerson::first_name, "Jon")
        .create()
        .on(&tx)
        .await
        .unwrap();
    person
        .assoc(RichPerson::treasures)
        .create(NqTreasure::new())
        .on(&tx)
        .await
        .unwrap();
    // L574 `assert_not_empty p.treasures` records the relation and its SQL.
    let (rows, sql) = capture(person.related(RichPerson::treasures).all().on(&tx)).await;
    check_relation_sql("L574", &sql);
    if rows.unwrap().is_empty() {
        panic!("the person has no treasure");
    }
    person.clone().destroy().on(&tx).await.unwrap();
    // L576 `assert_empty p.treasures` on the destroyed person.
    let (rows, sql) = capture(person.related(RichPerson::treasures).all().on(&tx)).await;
    check_relation_sql("L576", &sql);
    if !rows.unwrap().is_empty() {
        panic!("a destroyed person still has treasures");
    }
    let joins = raw::query::<(i64, i64)>(&format!(
        "SELECT rich_person_id, treasure_id FROM peoples_treasures WHERE rich_person_id = {}",
        *person.id.get()
    ))
    .all()
    .on(&tx)
    .await
    .unwrap();
    check(
        "L577",
        &select_all(
            &["rich_person_id", "treasure_id"],
            &joins
                .iter()
                .map(|(a, b)| vec![a.to_string(), b.to_string()])
                .collect::<Vec<_>>(),
        ),
    );
}
