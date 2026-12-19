//! `includes` of a `has_many :through` reads hop by hop (D1860): Rails' preloader reads the owners,
//! then the join rows, then the targets (`Post.includes(:tags)` is three statements), also nested
//! under another include (`Author.includes(posts: :tags)` is four). SQLite always, Postgres when
//! `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xi_ph_authors")]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "xi_ph_posts")]
#[belongs_to(author: Author)]
#[has_many(taggings: Tagging)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "xi_ph_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "xi_ph_taggings")]
#[belongs_to(post: Post)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let ann = Author::new()
        .set(Author::name, "Ann")
        .create()
        .on(db)
        .await?;
    let rust = Tag::new().set(Tag::name, "rust").create().on(db).await?;
    let sql = Tag::new().set(Tag::name, "sql").create().on(db).await?;
    for (title, tags) in [
        ("p1", vec![&rust, &sql]),
        ("p2", vec![]),
        ("p3", vec![&sql]),
    ] {
        let post = Post::new()
            .set(Post::author_id, ann.id)
            .set(Post::title, title)
            .create()
            .on(db)
            .await?;
        for t in tags {
            Tagging::new()
                .set(Tagging::post_id, post.id)
                .set(Tagging::tag_id, t.id)
                .create()
                .on(db)
                .await?;
        }
    }
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });

    let posts = Post::query()
        .order(Post::id)
        .includes(Post::tags)
        .all()
        .on(db)
        .await?;
    let sent = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(sent.len(), 3, "{sent:?}");
    assert!(
        sent[1].contains("xi_ph_taggings") && !sent[1].contains("xi_ph_tags\""),
        "{sent:?}"
    );
    let names: Vec<usize> = posts.iter().map(|p| p.tags().len()).collect();
    assert_eq!(names, [2, 0, 1]);

    let authors = Author::query()
        .includes(Author::posts.order(Post::id).includes(Post::tags))
        .all()
        .on(db)
        .await?;
    let sent = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(sent.len(), 4, "{sent:?}");
    assert_eq!(
        authors[0]
            .posts()
            .iter()
            .map(|p| p.tags().len())
            .collect::<Vec<_>>(),
        [2, 0, 1]
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE xi_ph_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xi_ph_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
            "CREATE TABLE xi_ph_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xi_ph_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_preload_hops: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_ph_taggings",
            "DROP TABLE IF EXISTS xi_ph_tags",
            "DROP TABLE IF EXISTS xi_ph_posts",
            "DROP TABLE IF EXISTS xi_ph_authors",
            "CREATE TABLE xi_ph_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xi_ph_posts (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
            "CREATE TABLE xi_ph_tags (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xi_ph_taggings (id bigserial PRIMARY KEY, post_id bigint NOT NULL, tag_id bigint NOT NULL)",
        ],
    )
    .await?;
    for table in [
        "xi_ph_taggings",
        "xi_ph_tags",
        "xi_ph_posts",
        "xi_ph_authors",
    ] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
