//! `sanitize_test.rb` (unit HY, D242): `sanitize_sql_like` is `loco_orm::sanitize_like` with Rails' default `\\`.

use loco_orm::{LikePattern, sanitize_like};
use loco_orm_conformance::ar::assoc::Post;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn sanitize__test_sanitize_sql_like() {
    let _cx = Cx::new(&[]).await;
    // `Binary.sanitize_sql_like("100%")`.
    check("L74", &sanitize_like("100%", '\\'));
    check("L75", &sanitize_like("snake_cased_string", '\\'));
    check("L76", &sanitize_like("C:\\Programs\\MsPaint", '\\'));
    check("L77", &sanitize_like("normal string 42", '\\'));
}

#[tokio::test]
async fn sanitize__test_sanitize_sql_like_example_use_case() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    // `where("title LIKE ?", sanitize_sql_like(term, "!"))`, as a method and as a scope: both are
    // the one typed `like` with a literal pattern, and the term is a bind, not part of the text.
    for key in ["L114", "L118"] {
        let q = Post::filter(Post::title.like(LikePattern::literal("20% _reduction_!", '!')));
        let (rows, sql) = capture(q.all(&tx)).await;
        rows.expect("query");
        check_match(key, sql.only(), r"LIKE (\?|\$1)");
    }
}
