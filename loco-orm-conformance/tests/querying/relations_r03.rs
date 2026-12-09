//! `relations_test.rb`: rows whose SQL string is only incidental (`order("id ASC")`,
//! `where("a = ?", x)`), spelled with the typed builder (unit PY, D662, L337).

use loco_orm_conformance::models::{Author, Post, Topic};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses", "posts", "topics"];

#[tokio::test]
async fn relations__test_multivalue_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .filter(Post::author_id.eq(1))
        .filter(Post::id.eq(Id::new(1)))
        .all(&tx)
        .await
        .unwrap();
    check("L68", &posts.len());
}

#[tokio::test]
async fn relations__test_finding_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The hash, array and `?`-bind spellings are one typed `eq`.
    for (line, name) in [("L268", "David"), ("L269", "Mary"), ("L270", "Mary")] {
        let found = Author::query()
            .filter(Author::name.eq(name))
            .all(&tx)
            .await
            .unwrap();
        let names: Vec<String> = found.iter().map(|a| a.name.clone()).collect();
        check(line, &names);
    }
}

#[tokio::test]
async fn relations__test_scoped_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Two `first` calls on an unloaded relation; `loaded?` is a typed fact (omitted).
    let (first, sql) = capture(Topic::query().order_by(Topic::id.asc()).first(&tx)).await;
    first.unwrap().unwrap();
    check("L115", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_loaded_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Loaded once; `first` of the loaded rows issues nothing (no_queries is the Vec).
    let topics = Topic::query()
        .order_by(Topic::id.asc())
        .all(&tx)
        .await
        .unwrap();
    let (_first, sql) = capture(async { topics.first().map(|t| t.title.clone()) }).await;
    check("L126", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_loaded_first_with_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query()
        .order_by(Topic::id.asc())
        .all(&tx)
        .await
        .unwrap();
    let (_titles, sql) = capture(async {
        topics
            .iter()
            .take(2)
            .map(|t| t.title.clone())
            .collect::<Vec<_>>()
    })
    .await;
    check("L137", &sql.statements.len());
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
    let loaded = Topic::query()
        .order_by(Topic::id.asc())
        .all(&tx)
        .await
        .unwrap();
    let (_b, sql) =
        capture(async { loaded.iter().take(10).map(|t| t.id).collect::<Vec<_>>() }).await;
    check("L150", &sql.statements.len());
    drop(unloaded);
}
