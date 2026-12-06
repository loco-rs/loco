//! `relation/update_all_test.rb` (unit R2, D171).

use loco_orm_conformance::models::{Comment, Post, WarehouseThing};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__update_all__test_update_all_with_non_standard_table_name() {
    let cx = Cx::new(&["warehouse-things"]).await;
    let tx = cx.tx().await;
    // `update_all(["value = ?", 0])` is `change().value(0)`.
    let n = WarehouseThing::filter(WarehouseThing::id.eq(Id::new(1)))
        .change()
        .value(0)
        .update_all(&tx)
        .await;
    check("L46", &n.map(|n| i64::try_from(n).unwrap()));
    let thing = WarehouseThing::find(Id::new(1), &tx).await.unwrap();
    check("L47", &thing.value);
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_blank_argument() {
    let cx = Cx::new(&["comments"]).await;
    let tx = cx.tx().await;
    // `Comment.update_all({})`: an empty list of attributes to change.
    let r = Comment::query().all_rows().change().update_all(&tx).await;
    check_err("L51", &r);
}

#[tokio::test]
async fn relation__update_all__test_update_all_with_order_and_limit_updates_subset_only() {
    let cx = Cx::new(&["authors", "author_addresses", "posts"]).await;
    let tx = cx.tx().await;
    // `author.posts_sorted_by_id_limited`: `has_many :posts, -> { order("posts.id").limit(1) }`.
    let limited = || {
        Post::filter(Post::author_id.eq(1))
            .order_by(Post::id.asc())
            .limit(1)
    };
    check(
        "L511",
        &limited().size(&tx).await.map(|n| i64::try_from(n).unwrap()),
    );
    check(
        "L512",
        &limited()
            .limit(2)
            .size(&tx)
            .await
            .map(|n| i64::try_from(n).unwrap()),
    );
    let n = limited()
        .change()
        .body("bulk update!")
        .update_all(&tx)
        .await;
    check("L513", &n.map(|n| i64::try_from(n).unwrap()));
    let welcome = Post::find(Id::new(1), &tx).await.unwrap();
    check("L514", &welcome.body);
    let thinking = Post::find(Id::new(2), &tx).await.unwrap();
    check("L515", &thinking.body);
}
