//! D1111: a relation read of an owner that is not stored yet. A post built with no key set reads no
//! author, and the read sends no statement (Rails: `Preloader` over unpersisted records is a no-op).
use loco_orm::prelude::*;

#[model(table_name = "sx_ur_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "sx_ur_posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[tokio::test]
async fn unsaved_belongs_to_reads_nothing() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    loco_orm::raw::execute(
        "CREATE TABLE sx_ur_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    )
    .run()
    .on(&db)
    .await?;
    loco_orm::raw::execute("CREATE TABLE sx_ur_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)")
        .run().on(&db)
        .await?;
    // A post that is not stored has no key: both reads are empty.
    assert!(Post::new()
        .related(Post::author)
        .first()
        .on(&db)
        .await?
        .is_none());
    assert!(Post::new()
        .set(Post::title, "t")
        .related(Post::author)
        .first()
        .on(&db)
        .await?
        .is_none());
    Ok(())
}
