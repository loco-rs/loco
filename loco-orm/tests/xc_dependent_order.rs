//! `dependent:` and the destroy callbacks stand in one list in Rails (D1936): a `has_many dependent: :destroy`
//! declared above the owner's `before_destroy` destroys its children first; `chain.dependents_here()` puts them
//! between two callbacks. A `belongs_to dependent: :destroy` target is not `destroyed_by_association`
//! (`belongs_to_association.rb` `handle_dependency`), a `has_many` child is. SQLite always, PostgreSQL when
//! `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn log(s: String) {
    LOG.lock().unwrap().push(s);
}

fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[model(table = "xc_do_owners", callbacks)]
#[has_many(kids: Kid, foreign_key = owner_id, dependent = delete)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table = "xc_do_kids", callbacks)]
pub struct Kid {
    pub id: Id<Kid>,
    pub owner_id: Option<Id<Owner>>,
    pub name: String,
}

#[model(table = "xc_do_posts", callbacks)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table = "xc_do_comments", callbacks)]
#[belongs_to(post: Post, foreign_key = post_id, dependent = delete)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Option<Id<Post>>,
    pub body: String,
}

impl Callbacks for Owner {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_destroy(|_| {
                log("owner first".to_owned());
                Ok(())
            })
            .dependents_here()
            .before_destroy(|_| {
                log("owner last".to_owned());
                Ok(())
            });
    }
}

impl Callbacks for Kid {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|_, by| {
            log(format!("kid by_association={by}"));
            Ok(())
        });
    }
}

impl Callbacks for Post {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|_, by| {
            log(format!("post by_association={by}"));
            Ok(())
        });
    }
}

impl Callbacks for Comment {
    fn callbacks(_: &mut Chain<Self>) {}
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run(db).await.unwrap();
    }
    let owner = Owner::new().name("o").create(db).await.unwrap();
    Kid::new()
        .owner_id(owner.id)
        .name("k")
        .create(db)
        .await
        .unwrap();
    take();
    owner.delete(db).await.unwrap();
    assert_eq!(
        take(),
        ["owner first", "kid by_association=true", "owner last"],
        "the dependents run where `dependents_here()` stands"
    );
    let post = Post::new().title("p").create(db).await.unwrap();
    let comment = Comment::new()
        .post_id(post.id)
        .body("c")
        .create(db)
        .await
        .unwrap();
    take();
    comment.delete(db).await.unwrap();
    assert_eq!(take(), ["post by_association=false"]);
}

#[tokio::test]
async fn sqlite_dependent_order() {
    let _g = SERIAL.lock().await;
    take();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &[
            "CREATE TABLE xc_do_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xc_do_kids (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER, name TEXT NOT NULL)",
            "CREATE TABLE xc_do_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
            "CREATE TABLE xc_do_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER, body TEXT NOT NULL)",
        ],
    )
    .await;
}

#[tokio::test]
async fn postgres_dependent_order() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let _g = SERIAL.lock().await;
    take();
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xc_do_owners, xc_do_kids, xc_do_posts, xc_do_comments",
            "CREATE TABLE xc_do_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xc_do_kids (id bigserial PRIMARY KEY, owner_id bigint, name text NOT NULL)",
            "CREATE TABLE xc_do_posts (id bigserial PRIMARY KEY, title text NOT NULL)",
            "CREATE TABLE xc_do_comments (id bigserial PRIMARY KEY, post_id bigint, body text NOT NULL)",
        ],
    )
    .await;
    raw::execute("DROP TABLE xc_do_owners, xc_do_kids, xc_do_posts, xc_do_comments")
        .run(&db)
        .await
        .unwrap();
}
