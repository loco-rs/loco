//! Fixtures follow-ups to D802 (D650): the foreign-key check after a load,
//! `record_timestamps = false` models, and `!omap` files. SQLite always, PostgreSQL when
//! `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fxe_parents")]
pub struct Parent {
    pub id: Id<Parent>,
    pub name: String,
}

#[model(table_name = "fxe_kids")]
pub struct Kid {
    pub id: Id<Kid>,
    pub parent_id: Option<i64>,
    pub name: String,
}

#[model(table_name = "fxe_stamped")]
pub struct Stamped {
    pub id: Id<Stamped>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "fxe_plain", record_timestamps = false)]
pub struct Plain {
    pub id: Id<Plain>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

async fn schema(db: &Db, dialect: Dialect) -> Result<()> {
    let (pk, ts) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY", "TIMESTAMP"),
        _ => ("bigint PRIMARY KEY", "timestamptz"),
    };
    let big = if dialect == Dialect::Sqlite {
        "INTEGER"
    } else {
        "bigint"
    };
    for t in ["fxe_kids", "fxe_parents", "fxe_stamped", "fxe_plain"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await?;
    }
    raw::execute(&format!(
        "CREATE TABLE fxe_parents (id {pk}, name text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fxe_kids (id {pk}, parent_id {big} REFERENCES fxe_parents(id) \
         DEFERRABLE INITIALLY IMMEDIATE, name text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    for t in ["fxe_stamped", "fxe_plain"] {
        raw::execute(&format!(
            "CREATE TABLE {t} (id {pk}, name text NOT NULL, \
             created_at {ts} NOT NULL DEFAULT '2000-01-01 00:00:00', \
             updated_at {ts} NOT NULL DEFAULT '2000-01-01 00:00:00')"
        ))
        .run()
        .on(db)
        .await?;
    }
    Ok(())
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    schema(db, dialect).await?;

    // A kid whose parent label names no row: the load fails, and nothing is kept.
    let dangling = Fixtures::new()
        .table::<Parent>("ann:\n  name: Ann\n")
        .unwrap()
        .table::<Kid>("tim:\n  parent_id: 424242\n  name: Tim\n")
        .unwrap();
    {
        let tx = db.begin().await?;
        let err = dangling.load().on(&tx).await.unwrap_err();
        assert!(
            matches!(&err, Error::Configuration(m) if m.starts_with("Foreign key violations found in your fixture data")),
            "a dangling key is Rails' fixture foreign key error, got {err:?}"
        );
    }

    // Kids added before their parents still load inside a transaction (PostgreSQL defers the
    // key to the check, which then passes).
    if dialect == Dialect::Postgres {
        let fx = Fixtures::new()
            .table::<Kid>("tim:\n  parent_id: 207281424\n  name: Tim\n")
            .unwrap()
            .table::<Parent>("ruby:\n  id: 207281424\n  name: Ruby\n")
            .unwrap();
        let tx = db.begin().await?;
        fx.load().on(&tx).await?;
        assert_eq!(Kid::count().on(&tx).await?, 1);
    }
    // And a consistent set loads and sticks.
    let ok = Fixtures::new()
        .table::<Parent>("ruby:\n  id: 7\n  name: Ruby\n")
        .unwrap()
        .table::<Kid>("tim:\n  parent_id: 7\n  name: Tim\n")
        .unwrap();
    assert_eq!(ok.load().on(db).await?, 2);
    assert_eq!(Kid::count().on(db).await?, 1);

    // record_timestamps = false: the timestamp columns stay NULL; the default fills them.
    let at = "2023-11-14T22:13:20Z".parse::<Timestamp>().unwrap();
    let fx = Fixtures::new()
        .at(at)
        .table::<Stamped>("a:\n  name: A\n")
        .unwrap()
        .table::<Plain>("b:\n  name: B\n")
        .unwrap();
    fx.load().on(db).await?;
    let a: Stamped = fx.get("a").on(db).await?;
    let b: Plain = fx.get("b").on(db).await?;
    assert_eq!(a.created_at, at);
    assert_eq!(a.updated_at, at);
    let default = "2000-01-01T00:00:00Z".parse::<Timestamp>().unwrap();
    assert_eq!(
        b.created_at, default,
        "record_timestamps = false leaves created_at alone"
    );
    assert_eq!(b.updated_at, default);

    // `!omap`: an ordered list of one-entry maps is the same as a map.
    let omap = Fixtures::new()
        .table::<Parent>("--- !omap\n- zed:\n    name: Z\n- amy:\n    name: A\n")
        .unwrap();
    assert_eq!(
        omap.labels::<Parent>(),
        vec!["zed", "amy"],
        "the order is kept"
    );
    assert!(Fixtures::new()
        .table::<Parent>("--- !omap\n- not a map\n")
        .is_err());

    for t in ["fxe_kids", "fxe_parents", "fxe_stamped", "fxe_plain"] {
        raw::execute(&format!("DROP TABLE {t}"))
            .run()
            .on(db)
            .await?;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("fixtures_extras: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, Dialect::Postgres).await
}
