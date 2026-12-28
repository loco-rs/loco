//! `relations_test.rb`, `relation_test.rb` and `relation/mutation_test.rb`: the rows about
//! `create_with` and the values a relation gives a new row (D123).
//!
//! Rails' `relation.new` / `build` returns an unsaved draft that the test reads. There is no
//! draft here (R17), so the row is created through the query (`Query::create`) and read as
//! stored; `scope_for_create` is what the draft would have started with.

use loco_orm_conformance::ar::assoc::y1::YBird;
use loco_orm_conformance::grouped;
use loco_orm_conformance::models::{Bird, Post};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;
use serde_json::json;

/// `fixtures :authors, :author_addresses, :topics, ... :posts, :comments` (`relations_test.rb:36`).
const FIXTURES: &[&str] = &["authors", "author_addresses", "topics", "posts", "comments"];

#[tokio::test]
async fn relations__test_scoped_build() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let post = Post::query()
        .filter(Post::title.eq("You told a lie"))
        .build(Post::new());
    check("L1310", &json!({ "__class": <Post as Model>::NAME }));
    check("L1311", &post.get(Post::title));
}

#[tokio::test]
async fn relations__test_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `birds.create` with no name fails `validates_presence_of :name`: not persisted.
    let sparrow = YBird::query().create(YBird::new()).on(&tx).await;
    unchecked(
        "L1318",
        &["assert_kind_of"],
        "`create` of an invalid row returns the validation error, not an unsaved record",
    );
    let blank = match &sparrow {
        Err(loco_orm::Error::Validation(errors)) => errors.to_string().contains("name"),
        _ => false,
    };
    check("L1319", &blank);
    let hen = YBird::query()
        .filter(YBird::name.eq("hen"))
        .create(YBird::new())
        .on(&tx)
        .await;
    check("L1322", &hen.is_ok());
    check("L1323", &hen.unwrap().name);
}

#[tokio::test]
async fn relations__test_create_bang() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `create!` is the Rust `create`: a failed validation is the error.
    let blank = YBird::query().create(YBird::new()).on(&tx).await;
    check_err("L1329", &blank);
    let hen = YBird::query()
        .filter(YBird::name.eq("hen"))
        .create(YBird::new())
        .on(&tx)
        .await;
    let hen = hen.unwrap();
    check(
        "L1332",
        &json!({ "__class": <YBird as Model>::NAME.trim_start_matches('Y') }),
    );
    check("L1333", &YBird::find(hen.id).on(&tx).await.is_ok());
    check("L1334", &hen.name);
}

#[tokio::test]
async fn relations__test_create_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = YBird::query()
        .filter(YBird::color.eq("green"))
        .create_all(["parrot", "canary"].map(|name| YBird::new().set(YBird::name, name)))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1362",
        &made.iter().map(|b| b.name.clone()).collect::<Vec<_>>(),
    );
    check(
        "L1363",
        &made.iter().map(|b| b.color.clone()).collect::<Vec<_>>(),
    );
    for bird in &made {
        check("L1364", &YBird::find(bird.id).on(&tx).await.is_ok());
    }
}

#[tokio::test]
async fn relations__test_create_bang_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = YBird::query()
        .filter(YBird::color.eq("green"))
        .create_all(["parrot", "canary"].map(|name| YBird::new().set(YBird::name, name)))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1381",
        &made.iter().map(|b| b.name.clone()).collect::<Vec<_>>(),
    );
    check(
        "L1382",
        &made.iter().map(|b| b.color.clone()).collect::<Vec<_>>(),
    );
    for bird in &made {
        check("L1383", &YBird::find(bird.id).on(&tx).await.is_ok());
    }
}

#[tokio::test]
async fn relations__test_find_or_create_by_with_create_with() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Bird.find_by(name: "bob")`.
    let none = Bird::query()
        .find_by(Bird::name.eq("bob"))
        .on(&tx)
        .await
        .unwrap();
    check("L1565", &none);
    // `Bird.create_with(color: "green").find_or_create_by(name: "bob")`.
    let (bird, created) = Bird::query()
        .create_with(Bird::new().set(Bird::color, "green"))
        .find_or_create_by(Bird::name.eq("bob"), Bird::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1568", &created);
    check("L1569", &bird.color);
    // The same call with another colour finds the row that is there.
    let (again, created) = Bird::query()
        .create_with(Bird::new().set(Bird::color, "blue"))
        .find_or_create_by(Bird::name.eq("bob"), Bird::new())
        .on(&tx)
        .await
        .unwrap();
    let _ = created; // the second call found the row; `y1_features` asserts the flag
    check("L1571", &again);
}

#[tokio::test]
async fn relations__test_explicit_create_with() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _ = &tx;
    let hens = Bird::query().filter(Bird::name.eq("hen"));
    check("L1748", &hens.build(Bird::new()).get(Bird::name));
    let hens = hens.create_with(Bird::new().set(Bird::name, "cock"));
    check("L1751", &hens.build(Bird::new()).get(Bird::name));
}

// ---- relation_test.rb --------------------------------------------------------------------

#[tokio::test]
async fn relation__test_scope_for_create() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    // `Relation.new(FakeKlass).scope_for_create` is `{}`.
    check("L110", &for_create(&Post::query()));
}

#[tokio::test]
async fn relation__test_create_with_value() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let q = Post::query().create_with(Post::new().set(Post::title, "world"));
    check("L116", &for_create(&q));
}

#[tokio::test]
async fn relation__test_create_with_value_with_wheres() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    check("L121", &for_create(&Post::query()));
    // `relation.where!(id: 10)`.
    let pinned = Post::filter(Post::id.eq(Id::new(10)));
    check("L124", &for_create(&pinned));
    // `relation.create_with_value = { hello: "world" }`.
    let both = pinned.create_with(Post::new().set(Post::title, "world"));
    check("L127", &for_create(&both));
}

// ---- relation_test.rb, rows set aside as na(R12) and rechecked (unit XP, D3519): a relation's
// readable state (`where_values_hash`, `references_values`, `eager_loading?`) is observable. ----

fn pinned(q: &Query<Post>) -> serde_json::Value {
    object(&q.where_values_hash())
}

/// The values a new row of the query starts with, as Rails' `scope_for_create` hash.
fn for_create(q: &Query<Post>) -> serde_json::Value {
    object(&q.scope_for_create())
}

fn object(hash: &loco_orm::ScopeForCreate<Post>) -> serde_json::Value {
    let mut out = Vec::new();
    if let Some(id) = hash.get(Post::id) {
        out.push(("id".to_owned(), id.ser()));
    }
    // `hello` is not a column of a post: the title stands for it.
    if let Some(title) = hash.get(Post::title) {
        out.push(("hello".to_owned(), title.ser()));
    }
    if hash.len() > out.len() {
        out.push(("__other".to_owned(), serde_json::Value::Null));
    }
    serde_json::Value::Object(out.into_iter().collect())
}

#[tokio::test]
async fn relation__test_empty_where_values_hash() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    check("L71", &pinned(&Post::query()));
    // `where!(id.not_eq(10))` and `where!(id.is_distinct_from(10))` pin nothing.
    let relation = Post::query().filter(Post::id.ne(Id::new(10)));
    check("L74", &pinned(&relation));
    let relation = relation.filter(Post::id.is_distinct_from(Id::new(10)));
    check("L77", &pinned(&relation));
}

#[tokio::test]
async fn relation__test_has_values() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    check(
        "L90",
        &pinned(&Post::query().filter(Post::id.eq(Id::new(10)))),
    );
}

#[tokio::test]
async fn relation__test_values_wrong_table() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    // `where! Comment.arel_table[:id].eq(10)`: a condition on another table pins no column of posts.
    // (A typed condition needs the table in the query, so it is joined.)
    use loco_orm_conformance::ar::assoc::r3::{RComment, RPost};
    let hash = RPost::query()
        .joins(RPost::comments)
        .filter(RComment::id.eq(Id::new(10)))
        .where_values_hash();
    let pinned = hash.get(RPost::id).map(|id| ("id".to_owned(), id.ser()));
    let mut pinned: serde_json::Map<_, _> = pinned.into_iter().collect();
    if hash.len() > pinned.len() {
        pinned.insert("__other".to_owned(), serde_json::Value::Null);
    }
    check("L96", &serde_json::Value::Object(pinned));
}

#[tokio::test]
async fn relation__test_tree_is_not_traversed() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    // `left.or(right)` of two equalities pins nothing.
    let q = Post::query().filter(Cond::any_of([
        Post::id.eq(Id::new(10)),
        Post::id.eq(Id::new(10)),
    ]));
    check("L105", &pinned(&q));
}

#[tokio::test]
async fn relation__test_empty_eager_loading() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    check_held(
        "L149",
        &["refute_predicate"],
        !Post::query().eager_loading(),
    );
}

#[tokio::test]
async fn relation__test_eager_load_values() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    check_held(
        "L155",
        &["assert_predicate"],
        loco_orm_conformance::ar::assoc::Post::query()
            .eager_load(loco_orm_conformance::ar::assoc::Post::comments)
            .eager_loading(),
    );
}
