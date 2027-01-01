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

#[tokio::test]
async fn a_soft_deleted_fixture_is_found_by_its_label() {
    for options in targets("own_ud_fixture").await {
        let db = Db::connect_with(options).await.unwrap();
        let (key, time) = if db.dialect() == Dialect::Sqlite {
            ("integer PRIMARY KEY", "datetime")
        } else {
            ("bigserial PRIMARY KEY", "timestamptz")
        };
        run(&db, "DROP TABLE IF EXISTS own_ud_posts").await;
        run(&db, &format!(
            "CREATE TABLE own_ud_posts (id {key}, title text NOT NULL, slug text NOT NULL, deleted_at {time})"
        ))
        .await;
        let set = loco_orm::fixtures::Fixtures::new()
            .table::<Post>("gone:\n  title: a\n  slug: a\n  deleted_at: 2026-01-02 03:04:05\n")
            .unwrap();
        set.load().on(&db).await.unwrap();
        assert_eq!(Post::count().on(&db).await.unwrap(), 0);
        let gone: Post = set.get("gone").on(&db).await.unwrap();
        assert!(gone.deleted_at.is_some());
    }
}

#[test]
fn a_page_is_mapped_by_a_conversion_that_can_fail() {
    let page = Page {
        items: vec!["1", "2"],
        page: 1,
        page_size: 2,
        total_items: 5,
        total_pages: 3,
    };
    let numbers = page.clone().try_map(str::parse::<i32>).unwrap();
    assert_eq!(
        (numbers.items, numbers.total_items, numbers.total_pages),
        (vec![1, 2], 5, 3)
    );
    let odd = Page {
        items: vec!["1", "x"],
        ..page
    };
    assert!(odd.try_map(str::parse::<i32>).is_err());
}
