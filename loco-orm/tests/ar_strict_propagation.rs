//! The strict mark reaches includes added after the call and the loads under a polymorphic
//! reference (D1346). SQLite always, Postgres when `ORM_PG_URL` is set. Guide `querying.md` §358.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "sp_posts")]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table = "sp_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

#[model(table = "sp_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
}

#[model(table = "sp_taggings")]
pub struct Tagging {
    pub id: Id<Tagging>,
    #[morph_to(Post, Item)]
    pub taggable: Option<Taggable>,
}

fn capture(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    seen
}

fn is_violation(error: &Error, model: &str, association: &str) -> bool {
    matches!(error, Error::StrictLoading { model: m, association: a, .. } if *m == model && *a == association)
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let post = Post::new().title("p").create(db).await?;
    Comment::new().post_id(post.id).create(db).await?;
    Tagging::new()
        .taggable(Some(Taggable::from(post.id)))
        .create(db)
        .await?;
    let seen = capture(db);

    // The mark called BEFORE `with`: the include added after it is strict too.
    seen.lock().unwrap().clear();
    let posts = Post::query()
        .strict_loading()
        .with(Post::comments)
        .all(db)
        .await?;
    assert_eq!(seen.lock().unwrap().len(), 2, "{:?}", seen.lock().unwrap());
    assert!(posts[0].is_strict_loading());
    assert!(posts[0].comments()[0].is_strict_loading());
    let error = posts[0].comments()[0]
        .related(Comment::post)
        .one(db)
        .await
        .unwrap_err();
    assert!(is_violation(&error, "Comment", "post"), "{error:?}");

    // An include added after `strict_loading()` carries nested includes with the mark as well.
    let posts = Post::query()
        .strict_loading()
        .with(Post::comments.with(Comment::post))
        .all(db)
        .await?;
    assert!(posts[0].comments()[0].is_strict_loading());
    assert!(posts[0].comments()[0].post().is_strict_loading());

    // The n_plus_one mark is adopted the same way.
    let posts = Post::query()
        .strict_loading_n_plus_one()
        .with(Post::comments)
        .all(db)
        .await?;
    assert!(!posts[0].is_strict_loading(), "one row reads as alone");
    assert!(!posts[0].comments()[0].is_strict_loading());

    // On an include: the mark reaches an include nested after it.
    let posts = Post::query()
        .with(Post::comments.strict_loading().with(Comment::post))
        .all(db)
        .await?;
    assert!(!posts[0].is_strict_loading());
    assert!(posts[0].comments()[0].is_strict_loading());
    assert!(posts[0].comments()[0].post().is_strict_loading());

    // Without a mark nothing is strict.
    let posts = Post::query().with(Post::comments).all(db).await?;
    assert!(!posts[0].comments()[0].is_strict_loading());

    // Under a polymorphic reference: the loads under each target model are marked.
    seen.lock().unwrap().clear();
    let taggings = Tagging::query()
        .with(Tagging::taggable.under::<Post, _>(Post::comments))
        .strict_loading()
        .all(db)
        .await?;
    let under = taggings[0].taggable().nested::<Post, _>().expect("a post");
    assert!(under.iter().all(|c| c.is_strict_loading()));
    // ... and in the other call order.
    let taggings = Tagging::query()
        .strict_loading()
        .with(Tagging::taggable.under::<Post, _>(Post::comments))
        .all(db)
        .await?;
    let under = taggings[0].taggable().nested::<Post, _>().expect("a post");
    assert_eq!(under.len(), 1);
    assert!(under.iter().all(|c| c.is_strict_loading()));
    // Unmarked: free.
    let taggings = Tagging::query()
        .with(Tagging::taggable.under::<Post, _>(Post::comments))
        .all(db)
        .await?;
    let under = taggings[0].taggable().nested::<Post, _>().expect("a post");
    assert!(under.iter().all(|c| !c.is_strict_loading()));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE sp_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
            "CREATE TABLE sp_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL)",
            "CREATE TABLE sp_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE sp_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, taggable_type TEXT, taggable_id INTEGER)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ar_strict_propagation: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS sp_taggings",
            "DROP TABLE IF EXISTS sp_items",
            "DROP TABLE IF EXISTS sp_comments",
            "DROP TABLE IF EXISTS sp_posts",
            "CREATE TABLE sp_posts (id bigserial PRIMARY KEY, title text NOT NULL)",
            "CREATE TABLE sp_comments (id bigserial PRIMARY KEY, post_id bigint NOT NULL)",
            "CREATE TABLE sp_items (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE sp_taggings (id bigserial PRIMARY KEY, taggable_type text, taggable_id bigint)",
        ],
    )
    .await?;
    for table in ["sp_taggings", "sp_items", "sp_comments", "sp_posts"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run(&db)
            .await?;
    }
    Ok(())
}
