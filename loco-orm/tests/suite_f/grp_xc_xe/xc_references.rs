//! `references` and `eager_loading?` (Rails `references_values`, `eager_loading?`, D2222): a `includes(..)` include whose table the
//! query refers to is read through a join.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::sql::raw_expr;

#[model(table_name = "xc_rf_posts")]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "xc_rf_comments")]
#[belongs_to(post: Post, foreign_key = post_id)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub label: String,
}

async fn db() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for sql in [
        "CREATE TABLE xc_rf_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
        "CREATE TABLE xc_rf_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, label TEXT NOT NULL)",
        "INSERT INTO xc_rf_posts (title) VALUES ('a'), ('b')",
        "INSERT INTO xc_rf_comments (post_id, label) VALUES (1, 'x'), (1, 'y'), (2, 'z')",
    ] {
        loco_orm::raw::execute(sql).run().on(&db).await.unwrap();
    }
    db
}

#[tokio::test]
async fn includes_become_eager_when_the_order_names_their_table() {
    let db = db().await;
    let plain = Post::query().includes(Post::comments);
    assert!(!plain.eager_loading());
    let ordered = Post::query()
        .includes(Post::comments)
        .order(raw_expr::<String>("xc_rf_comments.label desc"));
    assert!(ordered.eager_loading());
    assert_eq!(ordered.references_values(), ["xc_rf_comments"]);
    // The join is there: the order names a table the statement reads, and each post is one record.
    let rows = ordered.all().on(&db).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].comments().len() + rows[1].comments().len(), 3);
}

#[tokio::test]
async fn the_owner_table_in_an_order_text_is_not_a_reference_to_load() {
    let q = Post::query()
        .includes(Post::comments)
        .order(raw_expr::<String>("xc_rf_posts.title asc"));
    assert_eq!(q.references_values(), ["xc_rf_posts"]);
    assert!(!q.eager_loading());
}

#[tokio::test]
async fn references_names_the_table_of_a_relation() {
    let q = Post::query()
        .includes(Post::comments)
        .references(Post::comments);
    assert_eq!(q.references_values(), ["xc_rf_comments"]);
    assert!(q.eager_loading());
    let none = Post::query().references(());
    assert!(none.references_values().is_empty());
}

#[tokio::test]
async fn a_projection_preloads_the_record_its_key_names() {
    let db = db().await;
    let rows = Comment::query()
        .select((Comment::post_id, Comment::label))
        .with_related(Comment::post, |(post_id, _)| Some(*post_id))
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|(_, post)| post.is_some()));
    let titles: Vec<String> = rows
        .iter()
        .map(|(_, p)| p.as_ref().unwrap().title.clone())
        .collect();
    assert_eq!(titles, ["a", "a", "b"]);
}
