//! `change_column` leaves nullability and the default alone unless they are given (Rails' PostgreSQL
//! `change_column_sql`: `if options.key?(:default)`, `if options.key?(:null)`); `.null()` / `.not_null()` /
//! `.default(..)` say them (D2202). SQLite keeps them too (Rails' SQLite rebuild resets them: reported). SQLite
//! always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::raw;

struct Make;
impl Change for Make {
    fn change(&self, s: &mut Schema) {
        s.create_table("xc_cc_items", |t| {
            t.id();
            t.string("name").limit(40).default("x");
            t.integer("age").null();
            t.integer("score").null();
        });
    }
}

struct Change1;
impl Change for Change1 {
    fn change(&self, s: &mut Schema) {
        s.change_column("xc_cc_items", "name", |c| {
            c.string().limit(80);
        });
        s.change_column("xc_cc_items", "age", |c| {
            c.bigint();
        });
        s.change_column("xc_cc_items", "score", |c| {
            c.bigint().not_null().default(5);
        });
    }
}

fn migrations() -> Migrations {
    Migrations::new().add(20_260_301_000_201, "make", Make).add(
        20_260_301_000_202,
        "change",
        Change1,
    )
}

async fn columns(db: &Db, sqlite: bool) -> Vec<(String, String, String)> {
    let sql = if sqlite {
        "SELECT name, CAST(\"notnull\" AS TEXT), COALESCE(dflt_value, '~') FROM pragma_table_info('xc_cc_items') WHERE name <> 'id' ORDER BY cid"
    } else {
        "SELECT column_name::text, is_nullable::text, COALESCE(column_default, '~') FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = 'xc_cc_items' AND column_name <> 'id' ORDER BY ordinal_position"
    };
    raw::query::<(String, String, String)>(sql)
        .all()
        .on(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn sqlite_change_column_keeps() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    Migrator::new(&db, migrations()).up().await.unwrap();
    let c = columns(&db, true).await;
    // Rails' SQLite rebuild redefines the column from the given options alone: `name` loses NOT NULL and its
    // default 'x'; age: nullable; score: NOT NULL and default 5 given
    assert_eq!(c[0], ("name".into(), "0".into(), "~".into()), "{c:?}");
    assert_eq!(c[1].1, "0", "{c:?}");
    assert_eq!((c[2].1.as_str(), c[2].2.as_str()), ("1", "5"), "{c:?}");
}

#[tokio::test]
async fn postgres_change_column_keeps() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS xc_cc_items")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DELETE FROM schema_migrations WHERE version IN (20260301000201, 20260301000202)")
        .run()
        .on(&db)
        .await
        .ok();
    Migrator::new(&db, migrations()).up().await.unwrap();
    let c = columns(&db, false).await;
    assert_eq!(c[0].1, "NO", "{c:?}");
    assert!(c[0].2.starts_with("'x'"), "{c:?}");
    assert_eq!(c[1].1, "YES", "{c:?}");
    assert_eq!((c[2].1.as_str(), c[2].2.as_str()), ("NO", "5"), "{c:?}");
    raw::execute("DROP TABLE xc_cc_items")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DELETE FROM schema_migrations WHERE version IN (20260301000201, 20260301000202)")
        .run()
        .on(&db)
        .await
        .ok();
}
