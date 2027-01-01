//! Whether the value of a soft-deleted row is taken.
use super::*;

#[model(table_name = "own_ud_posts")]
pub struct Post {
    pub id: Id<Post>,
    #[validate(uniqueness)]
    pub title: String,
    #[validate(uniqueness(conditions = live))]
    pub slug: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

fn live(_: &Draft<Post>) -> Cond<Post> {
    Post::deleted_at.is_null()
}

#[tokio::test]
async fn a_deleted_row_keeps_its_value_unless_the_rule_looks_at_live_rows() {
    for options in targets("own_ud").await {
        let db = Db::connect_with(options).await.unwrap();
        let (key, time) = if db.dialect() == Dialect::Sqlite {
            ("integer PRIMARY KEY", "datetime")
        } else {
            ("bigserial PRIMARY KEY", "timestamptz")
        };
        run(&db, &format!(
            "CREATE TABLE own_ud_posts (id {key}, title text NOT NULL, slug text NOT NULL, deleted_at {time})"
        ))
        .await;
        let first = Post::new()
            .set(Post::title, "a")
            .set(Post::slug, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        first.destroy().on(&db).await.unwrap();
        let refused = Post::new()
            .set(Post::title, "a")
            .set(Post::slug, "b")
            .create()
            .on(&db)
            .await;
        assert!(matches!(refused, Err(Error::Validation(_))), "{refused:?}");
        Post::new()
            .set(Post::title, "b")
            .set(Post::slug, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
    }
}
