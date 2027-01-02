//! `adapter_test.rb` truncate / reset-key rows, on SQLite and, when
//! `ORM_PG_URL` is set, PostgreSQL.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
#![allow(non_snake_case)]

use super::scratch;
use loco_orm::integrity::disable_referential_integrity;
use loco_orm::migrate::DatabaseTasks;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Db, Error};

#[model(table_name = "tr_subscribers")]
pub struct Subscriber {
    pub id: Id<Subscriber>,
    pub name: String,
}

#[model(table_name = "tr_movies")]
pub struct Movie {
    pub id: Id<Movie>,
    pub name: String,
}

static LOCK: scratch::Serial = scratch::Serial::new("adapter_truncate_LOCK");

async fn dbs() -> Vec<Db> {
    let mut out = vec![Db::connect("sqlite::memory:").await.unwrap()];
    match crate::common::pg_url() {
        Ok(url) => out.push(Db::connect(&url).await.unwrap()),
        Err(_) => {
            eprintln!("adapter_truncate: ORM_PG_URL is not set; the Postgres run is skipped");
        }
    }
    out
}

async fn setup(db: &Db) {
    let pk = if db.dialect() == loco_orm::Dialect::Postgres {
        "BIGSERIAL PRIMARY KEY"
    } else {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    };
    raw::execute("DROP TABLE IF EXISTS tr_kids")
        .run()
        .on(db)
        .await
        .unwrap();
    for t in ["tr_subscribers", "tr_movies"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
        raw::execute(&format!("CREATE TABLE {t} (id {pk}, name TEXT NOT NULL)"))
            .run()
            .on(db)
            .await
            .unwrap();
        raw::execute(&format!("INSERT INTO {t} (name) VALUES ('a'), ('b')"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

async fn count(db: &Db, t: &str) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT COUNT(*) FROM {t}"))
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap()
        .0
}

#[tokio::test]
async fn adapter__test_truncate() {
    let _g = LOCK.lock().await;
    for db in dbs().await {
        setup(&db).await;
        DatabaseTasks::truncate_model::<Subscriber>(&db)
            .await
            .unwrap();
        assert_eq!(count(&db, "tr_subscribers").await, 0);
        assert_eq!(
            count(&db, "tr_movies").await,
            2,
            "other tables are untouched"
        );
    }
}

#[tokio::test]
async fn adapter__test_truncate_tables() {
    let _g = LOCK.lock().await;
    for db in dbs().await {
        setup(&db).await;
        DatabaseTasks::truncate_tables(&db, &[Subscriber::TABLE, Movie::TABLE])
            .await
            .unwrap();
        assert_eq!(count(&db, "tr_subscribers").await, 0);
        assert_eq!(count(&db, "tr_movies").await, 0);
        DatabaseTasks::truncate_tables(&db, &[]).await.unwrap();
    }
}

#[tokio::test]
async fn adapter__test_reset_empty_table_with_custom_pk() {
    let _g = LOCK.lock().await;
    for db in dbs().await {
        setup(&db).await;
        DatabaseTasks::truncate_model::<Movie>(&db).await.unwrap();
        if db.dialect() == loco_orm::Dialect::Postgres {
            db.schema().reset_pk_sequence("tr_movies").await.unwrap();
        }
        raw::execute("INSERT INTO tr_movies (name) VALUES ('x')")
            .run()
            .on(&db)
            .await
            .unwrap();
        let id = raw::query::<(i64,)>("SELECT MAX(id) FROM tr_movies")
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap()
            .0;
        assert_eq!(id, 1, "the key counter starts again from 1");
    }
}

#[tokio::test]
async fn adapter__test_reset_table_with_non_integer_pk() {
    let _g = LOCK.lock().await;
    for db in dbs().await {
        raw::execute("DROP TABLE IF EXISTS tr_words")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("CREATE TABLE tr_words (word VARCHAR(20) PRIMARY KEY)")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("INSERT INTO tr_words VALUES ('a')")
            .run()
            .on(&db)
            .await
            .unwrap();
        // no key sequence: a no-op, never an error
        let reset = db.schema().reset_pk_sequence("tr_words").await;
        let set = db.schema().set_pk_sequence("tr_words", 5).await;
        if db.dialect() == loco_orm::Dialect::Postgres {
            reset.unwrap();
            set.unwrap();
        } else {
            // sequences are a PostgreSQL feature; SQLite says so instead of guessing
            assert!(matches!(reset, Err(Error::Unsupported { .. })), "{reset:?}");
        }
        assert_eq!(count(&db, "tr_words").await, 1);
    }
}

#[tokio::test]
async fn adapter__test_disable_referential_integrity() {
    let _g = LOCK.lock().await;
    // A database of its own: the switch goes over every table, also one another test drops.
    let mut all = vec![Db::connect("sqlite::memory:").await.unwrap()];
    all.extend(
        crate::common::pg_database("truncate")
            .await
            .map(|(db, _)| db),
    );
    for db in all {
        setup(&db).await;
        raw::execute("DROP TABLE IF EXISTS tr_kids")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute(
            "CREATE TABLE tr_kids (id INTEGER PRIMARY KEY, parent_id BIGINT NOT NULL \
             REFERENCES tr_subscribers(id))",
        )
        .run()
        .on(&db)
        .await
        .unwrap();
        let r = disable_referential_integrity::<_, _, Error, _>(&db, async || {
            raw::execute("INSERT INTO tr_kids (id, parent_id) VALUES (1, 999)")
                .run()
                .on(&db)
                .await?;
            Ok(())
        })
        .await;
        // PostgreSQL without superuser warns and re-raises the violation; SQLite allows it.
        if db.dialect() == loco_orm::Dialect::Sqlite {
            r.unwrap();
        } else {
            assert!(
                r.is_ok() || matches!(r, Err(Error::ForeignKeyViolation(_))),
                "{r:?}"
            );
        }
        raw::execute("DROP TABLE tr_kids")
            .run()
            .on(&db)
            .await
            .unwrap();
    }
}
