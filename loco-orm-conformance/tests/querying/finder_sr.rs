//! `finder_test.rb`, unit SR (D575): rows that were n/a(R03) where the string or array condition
//! is only the vehicle. A text condition is `raw::condition`; a hash is the typed column condition.

use loco_orm::raw::condition;
use loco_orm_conformance::ar::assoc::e3::AsClass;
use loco_orm_conformance::ar::assoc::t3::Topic;
use loco_orm_conformance::ar::assoc::Company;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

const POSTS: &[&str] = &["posts", "comments", "authors", "author_addresses"];

/// The relation the oracle records: `{"__relation": class, "records": [..]}`.
fn relation(rows: loco_orm::Result<Vec<Post>>) -> loco_orm::Result<serde_json::Value> {
    rows.map(|r| serde_json::json!({ "__relation": "Post", "records": r.ser() }))
}

const TOPICS: &[&str] = &["topics"];

/// `Topic.where(<approved>).find(1)` finds the record for `false` and raises for `true`.
async fn approved_found_then_missing(first: &str, second: &str) {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let one = Id::<Topic>::new(1);
    check(
        first,
        &Topic::filter(Topic::approved.eq(false))
            .find(one)
            .on(&tx)
            .await,
    );
    check_err(
        second,
        &Topic::filter(Topic::approved.eq(true))
            .find(one)
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn finder__test_find_on_array_conditions() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    // `Topic.where(["approved = ?", approved]).find(1)`
    let find = |approved: bool| {
        Topic::filter(condition("approved = ?").bind(approved))
            .find(Id::new(1))
            .on(&tx)
    };
    check("L1375", &find(false).await);
    check_err("L1376", &find(true).await);
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_qualified_attribute_dot_notation_string() {
    approved_found_then_missing("L1385", "L1386").await;
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_qualified_attribute_dot_notation_symbol() {
    approved_found_then_missing("L1390", "L1391").await;
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_hashed_table_name() {
    approved_found_then_missing("L1395", "L1396").await;
}

#[tokio::test]
async fn finder__test_find_on_combined_explicit_and_hashed_table_names() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let one = Id::<Topic>::new(1);
    let find = |approved: bool, author: &str| {
        Topic::filter(Topic::approved.eq(approved))
            .filter(Topic::author_name.eq(author.to_owned()))
            .find(one)
            .on(&tx)
    };
    check("L1400", &find(false, "David").await);
    check_err("L1401", &find(true, "David").await);
    check_err("L1402", &find(false, "Melanie").await);
}

/// `where("name = '%s'", value)` and `where(["name = '%s'", value])`: loco-orm has no `sprintf` form, so the
/// value takes the place of a `?` in the same text.
async fn interpolation(lines: [&str; 4]) {
    let cx = Cx::new(&["companies", "topics"]).await;
    let tx = cx.tx().await;
    let by_name = |name: &str| {
        Company::filter(condition("name = ?").bind(name.to_owned()))
            .first()
            .on(&tx)
    };
    let signals = by_name("37signals").await.unwrap();
    check(
        lines[0],
        &signals
            .as_ref()
            .map(|c| serde_json::json!({ "__class": c.type_ })),
    );
    let bang = by_name("37signals!").await.unwrap();
    check(lines[1], &bang.as_ref().map(AsClass));
    let injected = by_name("37signals!' OR 1=1").await.unwrap();
    check(lines[2], &injected.as_ref().map(AsClass));
    let topic = Topic::filter(condition("id = ?").bind(1_i64))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        lines[3],
        &topic
            .written_on
            .map(|_| serde_json::json!({ "__class": "Time" })),
    );
}

#[tokio::test]
async fn finder__test_condition_interpolation() {
    interpolation(["L1469", "L1470", "L1471", "L1472"]).await;
}

#[tokio::test]
async fn finder__test_condition_array_interpolation() {
    interpolation(["L1476", "L1477", "L1478", "L1479"]).await;
}

#[tokio::test]
async fn finder__test_find_by_empty_in_condition() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let rows = Post::filter(condition("id in (?)").bind_list([0_i64; 0]))
        .all()
        .on(&tx)
        .await;
    check("L1810", &relation(rows));
}

#[tokio::test]
async fn finder__test_find_by_records() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let two = Post::query()
        .order(Post::id)
        .limit(2)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // `[p1, p2]` and `[p1, p2.id]`: the key of a record is named, `p.id`, so both lists are the same (D6209).
    let ids: Vec<Id<Post>> = two.iter().map(|p| p.id).collect();
    let rows = || {
        Post::filter(condition("id in (?)").bind_list(ids.clone()))
            .order(Post::id)
            .all()
            .on(&tx)
    };
    check("L1815", &relation(rows().await));
    check("L1816", &relation(rows().await));
}

#[tokio::test]
async fn finder__test_find_by_id_with_conditions_with_or() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let ids = [1, 2, 3].map(Id::<Post>::new);
    let rows = Post::filter(condition(r#"posts.id <= 3 OR posts."type" = 'Post'"#))
        .find_many(ids)
        .on(&tx)
        .await;
    check("L1795", &rows);
}

/// `Topic.select("author_name").find(1)`: the row holds what was selected and answers for the rest as Rails does.
#[tokio::test]
async fn finder__test_find_only_some_columns() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let topic = Topic::filter(Topic::id.eq(Id::new(1)))
        .select_partial(Topic::author_name)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `topic.title` and `topic.title?`
    check_err("L1364", &topic.get(Topic::title));
    check_err(
        "L1365",
        &topic.get(Topic::title).map(|title| title.is_some()),
    );
    check("L1366", &topic.read(Topic::title));
    check("L1367", &topic.get(Topic::author_name).unwrap());
    // `attribute_present?` by text, then by symbol.
    check("L1368", &topic.present(Topic::title));
    check("L1369", &topic.present(Topic::title));
    check("L1370", &topic.present(Topic::author_name));
    // `assert_respond_to topic, "author_name"`
    check("L1371", &topic.has(Topic::author_name));
}
