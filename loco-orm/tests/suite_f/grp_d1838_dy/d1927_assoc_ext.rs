//! D1927: `collection.size` of a `has_many` without a counter cache is a COUNT (Rails `size` of a
//! collection that is not loaded), and an extension written as a trait on the proxy reads
//! `proxy_association.owner` through `HasManyOf::owner`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::write::HasManyOf;

#[model(table_name = "d1927_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "d1927_posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

trait Ext {
    fn owner_name(&self) -> String;
}
impl Ext for HasManyOf<'_, author::posts> {
    fn owner_name(&self) -> String {
        self.owner().name.clone()
    }
}

#[tokio::test]
async fn size_counts_and_the_proxy_knows_its_owner() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE d1927_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    raw::execute("CREATE TABLE d1927_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL)")
        .run().on(&db)
        .await
        .unwrap();
    let ann = Author::new()
        .set(Author::name, "ann")
        .create()
        .on(&db)
        .await
        .unwrap();
    for _ in 0..3 {
        ann.assoc(Author::posts)
            .create(Post::new())
            .on(&db)
            .await
            .unwrap();
    }
    assert_eq!(ann.assoc(Author::posts).size().on(&db).await.unwrap(), 3);
    assert_eq!(ann.assoc(Author::posts).owner_name(), "ann");
}
