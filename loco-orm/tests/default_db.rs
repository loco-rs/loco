//! There is no process default database: a statement outside every scope names its database
//! with `.on(&db)`, and a scope is the only implicit way in.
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
async fn no_default_a_scope_is_the_way_in() {
    // No pool yet: nothing resolves, and that is an error, not a panic.
    assert!(matches!(Current::get(), Err(Error::Configuration(_))));
    assert!(matches!(loco_orm::now(), Err(Error::Configuration(_))));

    // One pool open is not a default either: outside a scope nothing resolves, and the
    // error names both ways out.
    let first = tagged("first").await;
    let none = Current::get().err().unwrap().to_string();
    assert!(none.contains("no database in scope"), "{none}");
    assert!(
        none.contains("db.scope(..)") && none.contains(".on(&db)"),
        "{none}"
    );
    let out: Result<(), Error> = loco_orm::transaction(async |_| Ok(())).await;
    assert!(matches!(out, Err(Error::Configuration(_))), "{out:?}");

    // A scope resolves, nested scopes included; leaving it leaves nothing behind.
    let second = tagged("second").await;
    second
        .scope(async {
            assert_eq!(tag().await.unwrap(), "second");
            first
                .scope(async { assert_eq!(tag().await.unwrap(), "first") })
                .await;
            assert_eq!(tag().await.unwrap(), "second");
        })
        .await;
    assert!(matches!(Current::get(), Err(Error::Configuration(_))));

    // `.on(&db)` works outside every scope.
    let (t,): (String,) = raw::query("SELECT tag FROM def_t")
        .one()
        .on(&first)
        .await
        .unwrap();
    assert_eq!(t, "first");

    // A scoped future cancelled mid-flight drops without panicking, inside its scope, and
    // leaves no scope behind.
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
    drop((first, second));
}

/// A guard is not the scope by itself; `scope` makes it one, savepoints included.
#[tokio::test]
async fn a_begin_guard_can_be_the_scope() {
    let db = tagged("guard").await;
    let count = || async {
        let (n,): (i64,) = raw::query("SELECT COUNT(*) FROM def_t").one().await?;
        Ok::<_, Error>(n)
    };
    let insert = || raw::execute("INSERT INTO def_t VALUES ('more')").run();

    let tx = db.begin().await.unwrap();
    tx.scope(async { insert().await.unwrap() }).await;
    let sp = tx.savepoint("sp").await.unwrap();
    let in_savepoint = sp
        .scope(async {
            insert().await.unwrap();
            count().await.unwrap()
        })
        .await;
    assert_eq!(in_savepoint, 3);
    sp.rollback().await.unwrap();
    assert_eq!(tx.scope(async { count().await.unwrap() }).await, 2);
    tx.rollback().await.unwrap();
    assert_eq!(db.scope(async { count().await.unwrap() }).await, 1);
    assert!(Current::get().is_err());
}
