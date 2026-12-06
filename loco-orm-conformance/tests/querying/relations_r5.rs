//! `relations_test.rb`: the remainder of the relation rows (unit R5, D181).

use loco_orm_conformance::ar::Minivan;
use loco_orm_conformance::models::{Bird, Topic};
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, ... :cars, :minivans, :cpk_orders` (`relations_test.rb:36`).
const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "topics",
    "entrants",
    "developers",
    "people",
    "companies",
    "developers_projects",
    "accounts",
    "categories",
    "categorizations",
    "categories_posts",
    "posts",
    "comments",
    "tags",
    "taggings",
    "cars",
    "minivans",
];

#[tokio::test]
async fn relations__test_do_not_double_quote_string_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Minivan.last`: no order of its own, so the key descending; spelled out here.
    let (van, sql) = capture(
        Minivan::query()
            .order_by(Minivan::minivan_id.desc())
            .first(&tx),
    )
    .await;
    let van = van.unwrap();
    check("L40", &van);
    check_sql("L40", &sql);
    let van = van.unwrap();
    let (found, sql) = capture(
        Minivan::filter(Minivan::minivan_id.eq(van.minivan_id.as_str())).all(&tx),
    )
    .await;
    check("L41", &found.unwrap().first().map(|v| v.minivan_id.clone()));
    check_sql("L41", &sql);
}

#[tokio::test]
async fn relations__test_do_not_double_quote_string_id_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (van, sql) = capture(
        Minivan::query()
            .order_by(Minivan::minivan_id.desc())
            .first(&tx),
    )
    .await;
    let van = van.unwrap();
    check("L46", &van);
    check_sql("L46", &sql);
    let van = van.unwrap();
    // Rails sends `= ?` for a one-element array, loco-orm `IN (?)`: the value is the check.
    let found = Minivan::filter(Minivan::minivan_id.in_list([van.minivan_id.clone()]))
        .all(&tx)
        .await
        .unwrap();
    check("L47", &found.into_iter().next());
}

#[tokio::test]
async fn relations__test_scoped() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topics.size` on an unloaded relation is a `COUNT(*)`; `assert_kind_of Relation` has no
    // counterpart (the query is typed).
    let (size, sql) = capture(Topic::query().size(&tx)).await;
    check("L74", &size.unwrap());
    check_sql("L74", &sql);
}

#[tokio::test]
async fn relations__test_to_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Bird.all.to_json` and `Bird.all.to_a.to_json` serialise the same rows: the table is empty.
    let (rows, sql) = capture(Bird::query().all(&tx)).await;
    let json = serde_json::Value::Array(rows.unwrap().iter().map(Ser::ser).collect()).to_string();
    check("L78", &json);
    check_sql("L78", &sql);
    let (rows, sql) = capture(Bird::query().all(&tx)).await;
    let json = serde_json::Value::Array(rows.unwrap().iter().map(Ser::ser).collect()).to_string();
    check("L79", &json);
    check_sql("L79", &sql);
}

#[tokio::test]
async fn relations__test_scoped_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topics.to_a` is the one load; `topics.size` on the array afterwards is plain data
    // (D178): the statement is the checkable part.
    let (topics, sql) = capture(Topic::query().all(&tx)).await;
    check_sql("L94", &sql);
    topics.unwrap();
}

#[tokio::test]
async fn relations__test_loaded_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // One load serves `to_a.size` twice (D178: the load is what Rails counts).
    let (topics, sql) = capture(Topic::query().load(&tx)).await;
    check("L104", &sql.statements.len());
    check_sql("L104", &sql);
    topics.unwrap();
}

#[tokio::test]
async fn relations__test_reload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (first, sql) = capture(Topic::query().load(&tx)).await;
    check_sql("L159", &sql);
    first.unwrap();
    let (second, sql) = capture(async {
        Topic::new().title("fake").create(&tx).await.unwrap();
        Topic::query().load(&tx).await
    })
    .await;
    check_sql("L168", &sql);
    check("L169", &second.unwrap().size());
}

#[tokio::test]
async fn relations__test_order_with_hash_and_symbol_generates_the_same_sql() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let d = cx.db().dialect();
    // `order(:id)` and `order(id: :asc)` are the one typed spelling.
    let symbol = Sql::of(&Topic::query().order_by(Topic::id.asc()), d);
    let hash = Sql::of(&Topic::query().order_by(Topic::id), d);
    // Rails asserts the two texts are equal and records the text; the text is checked only
    // when both spellings gave it (else the opposite order stands in, which cannot match).
    let both = if symbol.statements == hash.statements {
        symbol
    } else {
        Sql::of(&Topic::query().order_by(Topic::id.desc()), d)
    };
    check_relation_sql("L391", &both);
}
