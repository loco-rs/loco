//! `relations_test.rb` and `relation/where_test.rb`.

use loco_orm_conformance::models::{Author, Post};
use loco_orm_conformance::oracle::unchecked;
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

/// `[rails_author] & relation` and `relation & [rails_author]`: both are the one author. A loaded relation is a `Vec`, whose
/// intersection by key the test makes itself.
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

/// `Post.where(id: "1-foo")` and `Post.where(id: ["1-foo", "bar"])`: a key is typed, so the text is cast (to 1, and to 0
/// for `bar`) before the condition is built, not when the query runs.
#[tokio::test]
async fn relation__where__test_type_cast_is_not_evaluated_at_relation_build_time() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let key = |text: &str| Id::<Post>::new(loco_orm::types::cast::integer(text).unwrap());
    let why = "a condition takes a typed key, so the text is cast before it is built";
    unchecked("L40", &["assert_equal"], why);
    let one = Post::query().filter(Post::id.eq(key("1-foo")));
    check("L43", &one.all().on(&tx).await);
    unchecked("L45", &["assert_equal"], why);
    let list = Post::query().filter(Post::id.in_list([key("1-foo"), key("bar")]));
    check("L48", &list.all().on(&tx).await);
}
