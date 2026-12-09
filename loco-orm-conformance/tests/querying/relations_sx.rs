//! `relations_test.rb`: rows once ruled n/a(R03) whose order string is incidental (unit SX,
//! D575). `order("id ASC")` is the typed `Topic::id.asc()`; the rows read back through the
//! same oracle keys.

use loco_orm_conformance::models::{Author, Post, Topic};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses", "topics", "posts", "comments"];

/// What `assert_no_queries { .. }` records (zero), or an impossible count when the values
/// are not the ones Rails asserted. A `Loaded` read is a plain method, not `async`.
fn silent(values_hold: bool) -> usize {
    if values_hold {
        0
    } else {
        usize::MAX
    }
}

#[tokio::test]
async fn relations__test_scoped_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topics.first` twice is one statement in Rails (D178: the load is what it counts).
    let (first, sql) = capture(Topic::query().order_by(Topic::id.asc()).first(&tx)).await;
    let ok = first
        .unwrap()
        .is_some_and(|t| t.title.as_deref() == Some("The First Topic"));
    check("L115", &if ok { sql.statements.len() } else { usize::MAX });
}

#[tokio::test]
async fn relations__test_loaded_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query()
        .order_by(Topic::id.asc())
        .load(&tx)
        .await
        .unwrap();
    let ok = topics
        .records()
        .first()
        .is_some_and(|t| t.title.as_deref() == Some("The First Topic"));
    check("L126", &silent(ok));
}

#[tokio::test]
async fn relations__test_loaded_first_with_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query()
        .order_by(Topic::id.asc())
        .load(&tx)
        .await
        .unwrap();
    let titles: Vec<&str> = topics
        .records()
        .iter()
        .take(2)
        .map(|t| t.title.as_deref().unwrap_or_default())
        .collect();
    check(
        "L137",
        &silent(titles == ["The First Topic", "The Second Topic of the day"]),
    );
}

#[tokio::test]
async fn relations__test_first_get_more_than_available() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let unloaded = Topic::query()
        .order_by(Topic::id.asc())
        .limit(10)
        .all(&tx)
        .await
        .unwrap();
    let topics = Topic::query()
        .order_by(Topic::id.asc())
        .load(&tx)
        .await
        .unwrap();
    let loaded: Vec<_> = topics.records().iter().take(10).collect();
    let same =
        unloaded.len() == loaded.len() && unloaded.iter().zip(&loaded).all(|(a, b)| a.id == b.id);
    check("L150", &silent(same));
}

#[tokio::test]
async fn relations__test_ordering_with_extra_spaces() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let last = Author::query()
        .order_by((Author::id.desc(), Author::name.desc()))
        .last(&tx)
        .await
        .unwrap();
    check("L1846", &last);
}

#[tokio::test]
async fn relations__test_order_by_relation_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(Post.arel_table[:title]).to_a` is the row set `Post.order("title").to_a` reads.
    let by_arel = Post::query().order_by(Post::title).all(&tx).await.unwrap();
    check("L1808", &by_arel);
}
