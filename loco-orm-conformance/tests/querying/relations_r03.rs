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
