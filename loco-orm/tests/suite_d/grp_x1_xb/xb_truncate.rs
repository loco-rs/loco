//! Rails `adapter_test` reset rows (unit XB, D1833): `test_reset_empty_table_with_custom_pk`
//! (an emptied table whose key is not called `id`: after `reset_pk_sequence!` the next insert
//! gets key 1) and `test_reset_table_with_non_integer_pk` (no sequence, nothing to reset, the
//! text key is still insertable). PostgreSQL resets the sequence; SQLite has none, so the call
//! is a no-op and a table that was emptied restarts at 1 by itself.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

/// `reset_pk_sequence!`: PostgreSQL moves the key's sequence; SQLite has no sequences and says
/// so (`Unsupported`), its rowid already restarts after the table was emptied.
async fn reset(db: &Db, table: &str) {
    let r = db.schema().reset_pk_sequence(table).await;
    if db.dialect() == loco_orm::Dialect::Postgres {
        r.unwrap();
    } else {
        assert!(
            matches!(r, Err(loco_orm::Error::Unsupported { .. })),
            "{r:?}"
        );
    }
}

async fn run(url: &str) {
    let db = Db::connect(url).await.unwrap();
    let pg = url.starts_with("postgres");
    let pk = if pg {
        "serial primary key"
    } else {
        "integer primary key"
    };
    for t in ["xb_movies", "xb_subscribers"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    raw::execute(&format!(
        "CREATE TABLE xb_movies (movieid {pk}, name text not null)"
    ))
    .run()
    .on(&db)
    .await
    .unwrap();
    for n in ["a", "b", "c"] {
        raw::execute(&format!("INSERT INTO xb_movies (name) VALUES ('{n}')"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }

    // Movie.delete_all; reset_pk_sequence!; Movie.create -> id 1
    raw::execute("DELETE FROM xb_movies")
        .run()
        .on(&db)
        .await
        .unwrap();
    reset(&db, "xb_movies").await;
    raw::execute("INSERT INTO xb_movies (name) VALUES ('fight club')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let (id,) = raw::query::<(i64,)>("SELECT movieid FROM xb_movies")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(id, 1, "an emptied table restarts at 1");

    // With rows left, the next key is MAX + 1, not 1 (the sequence is moved, not rewound).
    raw::execute("INSERT INTO xb_movies (movieid, name) VALUES (40, 'forty')")
        .run()
        .on(&db)
        .await
        .unwrap();
    reset(&db, "xb_movies").await;
    raw::execute("INSERT INTO xb_movies (name) VALUES ('next')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let (max,) = raw::query::<(i64,)>("SELECT MAX(movieid) FROM xb_movies")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(max, 41);

    // Subscriber: a text key has no sequence; reset is a no-op and the key is writable.
    raw::execute("CREATE TABLE xb_subscribers (nick text primary key, name text)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DELETE FROM xb_subscribers")
        .run()
        .on(&db)
        .await
        .unwrap();
    reset(&db, "xb_subscribers").await;
    raw::execute("INSERT INTO xb_subscribers (nick, name) VALUES ('bob drake', 'robert drake')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let (n,) = raw::query::<(i64,)>("SELECT count(*) FROM xb_subscribers")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn reset_pk_sequence_on_an_emptied_custom_key_table_and_a_text_key_sqlite() {
    run("sqlite::memory:").await;
}

#[tokio::test]
async fn reset_pk_sequence_on_an_emptied_custom_key_table_and_a_text_key_postgres() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    run(&url).await;
}
