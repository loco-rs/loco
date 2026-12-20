//! `allow_retry` of a read (Rails `payload[:allow_retry]`, D2212): a typed select is retryable; a raw SQL fragment, or a
//! SQL function that is not an aggregate, is not, unless the fragment says `retryable()` (`Arel.sql(.., retryable: true)`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xc_ar_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub views: i32,
}

async fn flags(db: &Db, f: impl std::future::Future<Output = ()>) -> Vec<bool> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    db.on_statement(move |e| log.lock().unwrap().push(e.allow_retry()));
    f.await;
    #[allow(clippy::let_and_return)] // the guard must drop before `seen`
    let out = seen.lock().unwrap().clone();
    out
}

#[tokio::test]
async fn reads_are_retryable_unless_they_carry_raw_sql() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE xc_ar_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, views INTEGER NOT NULL)")
        .run().on(&db)
        .await
        .unwrap();
    let typed = Box::pin(flags(&db, async {
        Post::filter(Post::views.eq(1))
            .first()
            .on(&db)
            .await
            .unwrap();
    }))
    .await;
    assert_eq!(typed, [true]);
    let fragment = Box::pin(flags(&db, async {
        Post::filter(raw::condition("1 = 1"))
            .first()
            .on(&db)
            .await
            .unwrap();
    }))
    .await;
    assert_eq!(fragment, [false]);
    let marked = Box::pin(flags(&db, async {
        Post::filter(raw::condition("id IN (1,2)").retryable())
            .first()
            .on(&db)
            .await
            .unwrap();
    }))
    .await;
    assert_eq!(marked, [true]);
    let function = Box::pin(flags(&db, async {
        Post::filter(loco_orm::sql::abs(Post::views).eq(2))
            .first()
            .on(&db)
            .await
            .unwrap();
    }))
    .await;
    assert_eq!(function, [false]);
    // A raw select list is written as given, and is not retryable either; a bare column name is.
    let raw_list = flags(&db, async {
        Post::query()
            .select(loco_orm::sql::raw_expr::<String>("title AS custom_title"))
            .first()
            .on(&db)
            .await
            .unwrap();
    })
    .await;
    assert_eq!(raw_list, [false]);
    let bare = flags(&db, async {
        Post::query()
            .select(loco_orm::sql::unqualified_column::<String>("title"))
            .first()
            .on(&db)
            .await
            .unwrap();
    })
    .await;
    assert_eq!(bare, [true]);
    let aggregate = flags(&db, async {
        Post::query().count().on(&db).await.unwrap();
    })
    .await;
    assert_eq!(aggregate, [true]);
}
