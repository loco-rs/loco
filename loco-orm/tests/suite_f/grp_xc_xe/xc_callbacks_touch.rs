//! Deferred audit XC (D1848): `touch` runs in a transaction, so a hooked model's `before_commit` and
//! `after_commit` run at its commit, after `after_touch` (Rails `transactions.rb` `touch` wraps
//! `super` in `with_transaction_returning_status`; `after_touch` runs inside it). SQLite always,
//! PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;

static LOG: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static SERIAL: scratch::Serial = scratch::Serial::new("xc_callbacks_touch_SERIAL");

#[model(table_name = "xc_ct_posts", callbacks)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub updated_at: Timestamp,
}

impl Callbacks for Post {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_touch(|_| {
                LOG.lock().unwrap().push("after_touch");
                Ok(())
            })
            .before_commit(|_, _| LOG.lock().unwrap().push("before_commit"))
            .after_commit(|_, _| LOG.lock().unwrap().push("after_commit"));
    }
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let post = Post::new()
        .set(Post::title, "a")
        .create()
        .on(db)
        .await
        .unwrap();
    LOG.lock().unwrap().clear();
    post.touch().on(db).await.unwrap();
    assert_eq!(
        std::mem::take(&mut *LOG.lock().unwrap()),
        ["after_touch", "before_commit", "after_commit"]
    );
}

#[tokio::test]
async fn sqlite_touch_commit_order() {
    let _g = SERIAL.lock().await;
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &["CREATE TABLE xc_ct_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, updated_at TEXT NOT NULL)"],
    )
    .await;
}

#[tokio::test]
async fn postgres_touch_commit_order() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let _g = SERIAL.lock().await;
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xc_ct_posts",
            "CREATE TABLE xc_ct_posts (id bigserial PRIMARY KEY, title text NOT NULL, updated_at timestamptz NOT NULL)",
        ],
    )
    .await;
    raw::execute("DROP TABLE xc_ct_posts")
        .run()
        .on(&db)
        .await
        .unwrap();
}
