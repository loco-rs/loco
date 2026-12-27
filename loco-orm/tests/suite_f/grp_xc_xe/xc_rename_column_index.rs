//! `rename_column` renames the indexes named after the column (Rails `rename_column_indexes`,
//! `abstract/schema_statements.rb`), also when the table was made by an earlier migration run. SQLite always,
//! PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::raw;

struct Make;
impl Change for Make {
    fn change(&self, s: &mut Schema) {
        s.create_table("xc_rc_people", |t| {
            t.id();
            t.string("email").limit(60).null();
        });
        s.add_index("xc_rc_people", "email");
    }
}

struct Rename;
impl Change for Rename {
    fn change(&self, s: &mut Schema) {
        s.rename_column("xc_rc_people", "email", "mail");
    }
}

async fn indexes(db: &Db, sqlite: bool) -> Vec<String> {
    let sql = if sqlite {
        "SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'xc_rc_people' AND name NOT LIKE 'sqlite_%' ORDER BY name"
    } else {
        "SELECT indexname FROM pg_indexes WHERE tablename = 'xc_rc_people' AND indexname NOT LIKE '%_pkey' ORDER BY indexname"
    };
    raw::query::<(String,)>(sql)
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(n,)| n)
        .collect()
}

async fn run(db: &Db, sqlite: bool) {
    Migrator::new(db, Migrations::new().add(20_260_301_000_001, "make", Make))
        .up()
        .await
        .unwrap();
    // a later run with every migration in the list, as an app has them: the first is already applied
    Migrator::new(
        db,
        Migrations::new().add(20_260_301_000_001, "make", Make).add(
            20_260_301_000_002,
            "rename",
            Rename,
        ),
    )
    .up()
    .await
    .unwrap();
    assert_eq!(indexes(db, sqlite).await, ["index_xc_rc_people_on_mail"]);
}

#[tokio::test]
async fn sqlite_rename_column_index() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(&db, true).await;
}

#[tokio::test]
async fn postgres_rename_column_index() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS xc_rc_people")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DELETE FROM schema_migrations WHERE version IN (20260301000001, 20260301000002)")
        .run()
        .on(&db)
        .await
        .ok();
    run(&db, false).await;
    raw::execute("DROP TABLE xc_rc_people")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DELETE FROM schema_migrations WHERE version IN (20260301000001, 20260301000002)")
        .run()
        .on(&db)
        .await
        .ok();
}
