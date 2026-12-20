//! The process default database (D3822), in a process of its own: no other test opens a pool
//! here, so the first-connect default is this file's alone.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::items_after_statements,
    clippy::float_cmp,
    reason = "test code"
)]

use loco_orm::{raw, Current, Db, Error};

async fn tag() -> loco_orm::Result<String> {
    let (t,): (String,) = raw::query("SELECT tag FROM def_t")
        .one()
        .on(&Current::get()?)
        .await?;
    Ok(t)
}

async fn tagged(t: &str) -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE def_t (tag TEXT NOT NULL)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(&format!("INSERT INTO def_t VALUES ('{t}')"))
        .run()
        .on(&db)
        .await
        .unwrap();
    db
}

#[tokio::test]
async fn default_is_weak_and_a_scope_overrides_it() {
    // No pool yet: nothing resolves, and that is an error, not a panic.
    assert!(matches!(Current::get(), Err(Error::Configuration(_))));
    assert!(matches!(loco_orm::now(), Err(Error::Configuration(_))));

    // The one pool open is the default.
    let first = tagged("first").await;
    assert_eq!(tag().await.unwrap(), "first");

    // Two open and none set: no default, the same error as none at all.
    let second = tagged("second").await;
    let none = Current::get().err().unwrap().to_string();
    assert!(none.contains("no database in scope"), "{none}");
    drop(second);
    assert_eq!(tag().await.unwrap(), "first");
    let second = tagged("second").await;
    assert!(matches!(Current::get(), Err(Error::Configuration(_))));

    // An explicit scope always wins over the default, nested scopes included.
    second
        .scope(async {
            assert_eq!(tag().await.unwrap(), "second");
            first
                .scope(async { assert_eq!(tag().await.unwrap(), "first") })
                .await;
            assert_eq!(tag().await.unwrap(), "second");
        })
        .await;
    second.set_default();
    first
        .scope(async { assert_eq!(tag().await.unwrap(), "first") })
        .await;
    assert_eq!(tag().await.unwrap(), "second");

    // The default holds the pool weakly: once its last handle is dropped, nothing resolves,
    // although another pool is still open.
    drop(second);
    assert!(matches!(Current::get(), Err(Error::Configuration(_))));
    let out: Result<(), Error> = loco_orm::transaction(async |_| Ok(())).await;
    assert!(matches!(out, Err(Error::Configuration(_))), "{out:?}");

    // A scoped future cancelled mid-flight drops without panicking, inside its scope, and
    // leaves no scope behind (D3837, D3838).
    struct Probe;
    impl Drop for Probe {
        fn drop(&mut self) {
            assert!(Current::get().is_ok());
        }
    }
    let mut cancelled = Box::pin(first.scope_with(|| async {
        let _probe = Probe;
        assert_eq!(tag().await.unwrap(), "first");
        std::future::pending::<()>().await;
    }));
    assert!(futures::poll!(cancelled.as_mut()).is_pending());
    drop(cancelled);
    assert!(matches!(Current::get(), Err(Error::Configuration(_))));
    drop(first);
}
