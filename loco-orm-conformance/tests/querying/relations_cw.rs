//! `relations_test.rb`: rows once ruled n/a(R12) whose subject is a real query (unit CW, D581).
//! `Relation.create(Post, table: Post.arel_table.alias(..))` is the typed `from_alias::<A>()`;
//! `reorder(nil)` is `unscope(Clause::Order)`.

use loco_orm::Clause;
use loco_orm_conformance::ar::assoc::Post;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses", "posts", "comments", "categories", "categories_posts"];

loco_orm::alias!(
    /// `Post.arel_table.alias("omg_posts")`.
    OmgPosts = Post as "omg_posts"
);

#[tokio::test]
async fn relations__test_using_a_custom_table_affects_the_wheres() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, sql) = capture(async {
        let welcome = Post::find(Id::new(1), &tx).await?;
        Post::query()
            .from_alias::<OmgPosts>()
            .filter(Post::title.eq(welcome.title.clone()))
            .take(&tx)
            .await
    })
    .await;
    check("L2232", &post.unwrap().unwrap());
    check_sql("L2232", &sql);
}

#[tokio::test]
async fn relations__test_using_a_custom_table_with_joins_affects_the_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, sql) = capture(async {
        let welcome = Post::find(Id::new(1), &tx).await?;
        Post::query()
            .from_alias::<OmgPosts>()
            .join(Post::author)
            .filter(Post::title.eq(welcome.title.clone()))
            .take(&tx)
            .await
    })
    .await;
    check("L2238", &post.unwrap().unwrap());
    check_sql("L2238", &sql);
}

/// Whether any statement sent still carries an ORDER BY.
fn left_an_order(sql: &Sql) -> Option<bool> {
    sql.statements.iter().any(|s| s.to_lowercase().contains("order by")).then_some(true)
}

#[tokio::test]
async fn relations__test_order_with_reorder_nil_removes_the_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(
        Post::query()
            .order_by(Post::title.asc())
            .unscope(Clause::Order)
            .take(&tx),
    )
    .await;
    check("L2006", &left_an_order(&sql));
}

#[tokio::test]
async fn relations__test_reverse_order_with_reorder_nil_removes_the_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(
        Post::query()
            .order_by(Post::title.asc())
            .reverse_order()
            .unscope(Clause::Order)
            .take(&tx),
    )
    .await;
    check("L2012", &left_an_order(&sql));
}
