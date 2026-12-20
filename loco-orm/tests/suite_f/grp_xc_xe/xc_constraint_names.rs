//! Constraint names are Rails' (D1934): a foreign key is `fk_rails_` and the first ten hex digits of the SHA-256 of
//! `"<table>_<column>_fk"` and keeps its name through `rename_table`; a named check keeps the name it is given.
//! SQLite always (the names are in the table's SQL), PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::raw;

struct Make;
impl Change for Make {
    fn change(&self, s: &mut Schema) {
        s.create_table("xc_cn_people", |t| {
            t.id();
            t.integer("age").null();
        });
        s.create_table("xc_cn_posts", |t| {
            t.id();
            t.bigint("author_id").null();
        });
        s.add_foreign_key("xc_cn_posts", "xc_cn_people")
            .column("author_id");
        s.add_check_constraint("xc_cn_people", "age_nonneg", "age >= 0");
    }
}

struct Rename;
impl Change for Rename {
    fn change(&self, s: &mut Schema) {
        s.rename_table("xc_cn_posts", "xc_cn_articles");
    }
}

fn migrations() -> Migrations {
    Migrations::new().add(20_260_301_000_101, "make", Make).add(
        20_260_301_000_102,
        "rename",
        Rename,
    )
}

#[tokio::test]
async fn sqlite_constraint_names() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    Migrator::new(&db, migrations()).up().await.unwrap();
    let sql: Vec<(String,)> = raw::query(
        "SELECT sql FROM sqlite_master WHERE name IN ('xc_cn_articles', 'xc_cn_people')",
    )
    .all()
    .on(&db)
    .await
    .unwrap();
    let all = sql.into_iter().map(|(s,)| s).collect::<Vec<_>>().join("\n");
    // SQLite writes a foreign key inline, unnamed; the check keeps its given name
    assert!(
        all.contains("CONSTRAINT \"age_nonneg\"") || all.contains("CONSTRAINT age_nonneg"),
        "{all}"
    );
}

#[tokio::test]
async fn postgres_constraint_names() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for t in ["xc_cn_articles", "xc_cn_posts", "xc_cn_people"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t} CASCADE"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    raw::execute("DELETE FROM schema_migrations WHERE version IN (20260301000101, 20260301000102)")
        .run()
        .on(&db)
        .await
        .ok();
    Migrator::new(&db, migrations()).up().await.unwrap();
    let names: Vec<(String,)> = raw::query(
        "SELECT conname FROM pg_constraint WHERE conrelid IN ('xc_cn_articles'::regclass, 'xc_cn_people'::regclass) AND contype IN ('f', 'c') ORDER BY conname",
    )
    .all().on(&db)
    .await
    .unwrap();
    let names: Vec<String> = names.into_iter().map(|(n,)| n).collect();
    // the hash of the table the key was made on (`xc_cn_posts`), unchanged by the rename to `xc_cn_articles`
    assert_eq!(
        names,
        ["age_nonneg", "fk_rails_6a3293d47d"]
            .map(String::from)
            .to_vec(),
        "{names:?}"
    );
    for t in ["xc_cn_articles", "xc_cn_people"] {
        raw::execute(&format!("DROP TABLE {t} CASCADE"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    raw::execute("DELETE FROM schema_migrations WHERE version IN (20260301000101, 20260301000102)")
        .run()
        .on(&db)
        .await
        .ok();
}
