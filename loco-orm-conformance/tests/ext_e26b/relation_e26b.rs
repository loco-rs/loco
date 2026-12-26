//! `relations_test.rb`, `relation/where_test.rb`, `relation/update_all_test.rb`.

use loco_orm_conformance::ar::assoc::t1::hmt::{Pet, Toy};
use loco_orm_conformance::models::{Author, Post};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "posts",
    "comments",
    "pets",
    "toys",
    "owners",
    "people",
    "developers",
    "companies",
    "tags",
    "taggings",
    "treasures",
    "warehouse-things",
];

fn n(v: impl TryInto<i64>) -> i64 {
    v.try_into().ok().unwrap()
}

/// `[rails_author] & relation` and `relation & [rails_author]`: both are the one author.
#[tokio::test]
async fn relations__test_intersection_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = Author::query()
        .filter(Author::name.eq("David"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let rails_author = found.first().cloned().unwrap();
    let left: Vec<_> = vec![rails_author.clone()]
        .into_iter()
        .filter(|a| found.iter().any(|f| f.id == a.id))
        .collect();
    let right: Vec<_> = found
        .iter()
        .filter(|f| f.id == rails_author.id)
        .cloned()
        .collect();
    check("L1837", &left);
    check("L1838", &right);
}

/// `Post.where(id: "1-foo")`: the cast happens when the query runs, not when it is built. loco-orm
/// takes a typed id, so the value Rails casts to is the one the port binds.
#[tokio::test]
async fn relation__where__test_type_cast_is_not_evaluated_at_relation_build_time() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.where(id: "1-foo")` casts to 1 when run; the first call-count assertions (L40, L45)
    // count Ruby `Type::Value#cast` calls and have no counterpart.
    let one = Post::query()
        .filter(Post::id.eq(Id::new(1)))
        .all()
        .on(&tx)
        .await;
    check("L43", &one);
    let list = Post::query()
        .filter(Post::id.in_list([Id::new(1)]))
        .all()
        .on(&tx)
        .await;
    check("L48", &list);
}

/// `Pet.joins("FULL OUTER JOIN toys ON toys.pet_id = pets.pet_id").where(toys: { name: ["Bone", nil] })`.
/// The typed left join selects the same pets: every pet is on its side of the join.
#[tokio::test]
async fn relation__update_all__test_update_all_with_string_joins_can_reference_joined_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pets = || {
        Pet::query()
            .left_joins(Pet::toys)
            .filter(Toy::name.eq("Bone") | Toy::name.is_null())
    };
    check("L203", &pets().exists().on(&tx).await);
    let updated = pets()
        .change()
        .set(Pet::name, joined::<Pet, _>(coalesce(Toy::name, "Toyless")))
        .update_all()
        .on(&tx)
        .await;
    check("L204", &updated.map(n));
    let missing = Pet::query()
        .filter(!Pet::toys.exists())
        .first()
        .on(&tx)
        .await;
    check("L205", &missing.map(|p| p.and_then(|p| p.name)));
    let with_toys = Pet::query().joins(Pet::toys).first().on(&tx).await;
    check("L206", &with_toys.map(|p| p.and_then(|p| p.name)));
}
