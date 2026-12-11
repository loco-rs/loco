//! `relation/where_test.rb` and `relation/select_test.rb` rows left at na(R03) (unit XP, D3506):
//! `where(posts: { "id" => id })` is the typed condition on `posts.id`; a blank `where` (`[]`, `{}`,
//! `nil`, `""`) is `raw::condition("")`, which adds nothing; `select(posts: [:title, "title as
//! post_title"])` is a select of the column and a `sql::raw_expr`.

use loco_orm::raw::condition;
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::f1::Edge;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__where__test_where_with_table_name() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .order_by(Post::id.asc())
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let found = Post::filter(Post::id.eq(post.id)).first(&tx).await.unwrap();
    check("L381", &found);
}

#[tokio::test]
async fn relation__where__test_where_with_blank_conditions() {
    let cx = Cx::new(&["edges"]).await;
    let tx = cx.tx().await;
    // `[[], {}, nil, ""].each { |blank| Edge.where(blank).order("sink_id").to_a.size }`: the four
    // Ruby blanks are one Rust spelling.
    for _ in 0..4 {
        let rows = Edge::filter(condition(""))
            .order_by(Edge::sink_id.asc())
            .all(&tx)
            .await
            .unwrap();
        check("L398", &(rows.len() as i64));
    }
}

#[tokio::test]
async fn relation__select__test_select_with_hash_argument_without_aliases() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let (title, post_title) = Post::query()
        .order_by(Post::id.asc())
        .select((Post::title, raw_expr::<String>("title as post_title")))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L106", &title);
    check("L107", &post_title);
}
