//! `preventing_writes()` (unit ST, D1000): Rails `while_preventing_writes` as a value. A write
//! through the guard is `Error::ReadOnly` and never reaches the database; reads, CTEs and
//! comment-prefixed selects go through. SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "st_subscribers")]
pub struct Subscriber {
    pub id: Id<Subscriber>,
    pub nick: String,
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let guard = db.preventing_writes();
    assert!(guard.is_preventing_writes());
    assert!(!db.is_preventing_writes());

    // Model writes are refused, and nothing was stored.
    let created = Subscriber::new()
        .set(Subscriber::nick, "a")
        .create()
        .on(&guard)
        .await;
    assert!(
        matches!(created, Err(Error::ReadOnly { .. })),
        "{created:?}"
    );
    assert_eq!(Subscriber::query().count().on(db).await.unwrap(), 0);

    let row = Subscriber::new()
        .set(Subscriber::nick, "138853948594")
        .create()
        .on(db)
        .await
        .unwrap();
    let updated = row
        .clone()
        .change()
        .set(Subscriber::nick, "9989")
        .update()
        .on(&guard)
        .await;
    assert!(
        matches!(updated, Err(Error::ReadOnly { .. })),
        "{updated:?}"
    );
    let deleted = Subscriber::query()
        .filter(Subscriber::nick.eq("138853948594"))
        .delete_all()
        .on(&guard)
        .await;
    assert!(
        matches!(deleted, Err(Error::ReadOnly { .. })),
        "{deleted:?}"
    );
    assert_eq!(
        Subscriber::find(row.id).on(db).await.unwrap().nick,
        "138853948594"
    );

    // Raw writes, however they are dressed.
    for sql in [
        "INSERT INTO st_subscribers(nick) VALUES ('x')",
        "/* some comment */ INSERT INTO st_subscribers(nick) VALUES ('x')",
        "-- some comment\nINSERT INTO st_subscribers(nick) VALUES ('x')",
        "  (INSERT INTO st_subscribers(nick) VALUES ('x'))",
    ] {
        let out = raw::execute(sql).run().on(&guard).await;
        assert!(matches!(out, Err(Error::ReadOnly { .. })), "{sql}: {out:?}");
    }
    let many_comments = format!(
        "{}INSERT INTO st_subscribers(nick) VALUES ('x')",
        "-- comment\n".repeat(50)
    );
    assert!(matches!(
        raw::execute(&many_comments).run().on(&guard).await,
        Err(Error::ReadOnly { .. })
    ));

    // Reads are fine: model reads, a CTE, and selects behind comments.
    assert_eq!(Subscriber::query().count().on(&guard).await.unwrap(), 1);
    for sql in [
        "WITH m AS (SELECT * FROM st_subscribers) SELECT * FROM m",
        "/* some comment */ SELECT * FROM st_subscribers",
        "-- some comment\n-- comment about INSERT\nSELECT * FROM st_subscribers",
    ] {
        raw::execute(sql)
            .run()
            .on(&guard)
            .await
            .map_or_else(|e| panic!("{sql}: {e:?}"), |_| ());
    }
    assert!(loco_orm::is_read_statement("Select 1"));
    assert!(!loco_orm::is_read_statement("DROP TABLE x"));
}

#[tokio::test]
async fn sqlite_prevents_writes() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &["CREATE TABLE st_subscribers (id INTEGER PRIMARY KEY AUTOINCREMENT, nick TEXT NOT NULL)"],
    )
    .await;
}

#[tokio::test]
async fn postgres_prevents_writes() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS st_subscribers",
            "CREATE TABLE st_subscribers (id bigserial PRIMARY KEY, nick text NOT NULL)",
        ],
    )
    .await;
}
