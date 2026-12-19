//! Rails `finder_test#test_exists_with_polymorphic_relation` (unit XB, D1833): on a relation
//! that joins a polymorphic `has_many` and filters on the joined table
//! (`Post.tagged_with_comment("tagging comment")`), `exists` answers for the relation as it
//! stands and for the relation narrowed by a column list, a `LIKE`, and the post's own key. The
//! key is the posts' `id`, not the taggings' (both tables have one), and a key or title that
//! is not there answers false. SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

use super::common;

#[model(table_name = "xb_ex_posts")]
#[has_many(taggings: Tagging, as = taggable)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub body: String,
}

#[model(table_name = "xb_ex_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
}

#[model(table_name = "xb_ex_taggings")]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub comment: Option<String>,
    #[polymorphic(Post, Item)]
    pub taggable: Option<Taggable>,
}

fn ddl(dialect: Dialect) -> [&'static str; 6] {
    let pk = if dialect == Dialect::Sqlite {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    } else {
        "bigserial PRIMARY KEY"
    };
    let _ = pk;
    match dialect {
        Dialect::Sqlite => [
            "DROP TABLE IF EXISTS xb_ex_posts",
            "DROP TABLE IF EXISTS xb_ex_items",
            "DROP TABLE IF EXISTS xb_ex_taggings",
            "CREATE TABLE xb_ex_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, body TEXT NOT NULL)",
            "CREATE TABLE xb_ex_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xb_ex_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, comment TEXT, taggable_type TEXT, taggable_id INTEGER)",
        ],
        _ => [
            "DROP TABLE IF EXISTS xb_ex_posts",
            "DROP TABLE IF EXISTS xb_ex_items",
            "DROP TABLE IF EXISTS xb_ex_taggings",
            "CREATE TABLE xb_ex_posts (id bigserial PRIMARY KEY, title text NOT NULL, body text NOT NULL)",
            "CREATE TABLE xb_ex_items (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xb_ex_taggings (id bigserial PRIMARY KEY, comment text, taggable_type text, taggable_id bigint)",
        ],
    }
}

/// `scope :tagged_with_comment, ->(comment) { joins(:taggings).where(taggings: { comment: }) }`
fn tagged_with_comment(comment: &str) -> Query<Post, (Post, Tagging)> {
    Post::query()
        .joins(Post::taggings)
        .filter(Tagging::comment.eq(comment))
}

#[tokio::test]
async fn exists_on_a_relation_that_joins_a_polymorphic_has_many() -> Result<()> {
    for db in common::dbs("xb_ex_polymorphic").await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run().on(&db).await?;
        }
        // Pad the tables so that the posts' key and the taggings' key differ.
        Tagging::new()
            .set(Tagging::comment, Some("other".into()))
            .create()
            .on(&db)
            .await?;
        Tagging::new()
            .set(Tagging::comment, Some("other".into()))
            .create()
            .on(&db)
            .await?;
        let post = Post::new()
            .set(Post::title, "Post")
            .set(Post::body, "default")
            .create()
            .on(&db)
            .await?;
        Tagging::new()
            .set(Tagging::comment, Some("tagging comment".into()))
            .set(Tagging::taggable, Some(Taggable::from(post.id)))
            .create()
            .on(&db)
            .await?;
        // A tagging with the same comment on a different taggable type does not count.
        let item = Item::new().set(Item::name, "dvd").create().on(&db).await?;
        Tagging::new()
            .set(Tagging::comment, Some("elsewhere".into()))
            .set(Tagging::taggable, Some(Taggable::from(item.id)))
            .create()
            .on(&db)
            .await?;

        let rel = || tagged_with_comment("tagging comment");
        // exists?(title: ["Post"])
        assert!(
            rel()
                .filter(Post::title.in_list(vec!["Post"]))
                .exists()
                .on(&db)
                .await?
        );
        // exists?(["title LIKE ?", "Post%"])
        assert!(
            rel()
                .filter(Post::title.like("Post%"))
                .exists()
                .on(&db)
                .await?
        );
        // exists?
        assert!(rel().exists().on(&db).await?);
        // exists?(post.id)
        assert!(rel().filter(Post::id.eq(post.id)).exists().on(&db).await?);
        // The relation narrows: other title, other comment, another post's key.
        assert!(
            !rel()
                .filter(Post::title.eq("Nope"))
                .exists()
                .on(&db)
                .await?
        );
        assert!(!tagged_with_comment("missing").exists().on(&db).await?);
        assert!(!tagged_with_comment("elsewhere").exists().on(&db).await?);
        let other = Post::new()
            .set(Post::title, "Post")
            .set(Post::body, "x")
            .create()
            .on(&db)
            .await?;
        assert!(!rel().filter(Post::id.eq(other.id)).exists().on(&db).await?);
    }
    Ok(())
}
