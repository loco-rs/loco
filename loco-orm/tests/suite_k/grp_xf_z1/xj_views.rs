//! Views (D1880): the schema dump lists views, a PostgreSQL materialized view is a view to
//! `views()` / `view_exists`, it is stale until `refresh_materialized_view`, and SQLite refuses.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set. Guide: migrations.md §3.9, `## 518.`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{DumpOptions, Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::sql::*;

#[model(table_name = "xjv_items")]
pub struct Item {
    pub id: Id<Item>,
    pub qty: i32,
}

#[model(view, table_name = "xjv_totals")]
pub struct Total {
    #[primary_key]
    pub id: Id<Item>,
    pub doubled: i64,
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("xjv_items", |t| {
            t.id();
            t.integer("qty");
        });
        s.create_view("xjv_plain", "SELECT id, qty FROM xjv_items WHERE qty > 0");
        s.create_materialized_view(
            "xjv_totals",
            "SELECT id, (qty * 2)::bigint AS doubled FROM xjv_items",
        );
    }
}

async fn run(db: &Db) -> Result<()> {
    let pg = db.dialect() == loco_orm::Dialect::Postgres;
    // the materialized view exists on PostgreSQL only; SQLite keeps a plain view of the same name
    let all = if pg {
        Migrations::new().add(20_260_101_000_001, "create", Create)
    } else {
        Migrations::new().add(20_260_101_000_001, "create", CreatePlain)
    };
    Migrator::new(db, all).up().await?;

    let names = db.schema().views().await?;
    assert!(names.contains(&"xjv_plain".to_owned()));
    assert!(names.contains(&"xjv_totals".to_owned())); // a matview is a view (Rails `views`)

    let dump = db.dump_schema(&DumpOptions::default()).await?;
    let text = dump.render();
    assert!(
        text.contains("s.create_view(\"xjv_plain\", \"SELECT"),
        "{text}"
    );
    assert_eq!(
        text.contains("s.create_materialized_view(\"xjv_totals\""),
        pg,
        "{text}"
    );

    Item::new().set(Item::qty, 2).create().on(db).await?;
    if pg {
        // created empty-handed: the view holds the rows of the last refresh
        assert_eq!(Total::query().count().on(db).await?, 0);
        db.refresh_materialized_view::<Total>(false).await?;
        let sum: Option<i64> = Total::query()
            .select(sum(Total::doubled))
            .one()
            .on(db)
            .await?;
        assert_eq!(sum, Some(4));
    } else {
        let err = db
            .refresh_materialized_view::<Total>(false)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Unsupported { .. }));
    }
    Ok(())
}

struct CreatePlain;
impl Change for CreatePlain {
    fn change(&self, s: &mut Schema) {
        s.create_table("xjv_items", |t| {
            t.id();
            t.integer("qty");
        });
        s.create_view("xjv_plain", "SELECT id, qty FROM xjv_items WHERE qty > 0");
        s.create_view("xjv_totals", "SELECT id, qty * 2 AS doubled FROM xjv_items");
    }
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("xj_views: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for stmt in [
        "DROP VIEW IF EXISTS xjv_plain",
        "DROP MATERIALIZED VIEW IF EXISTS xjv_totals",
        "DROP TABLE IF EXISTS xjv_items",
        "DELETE FROM schema_migrations WHERE version = '20260101000001'",
    ] {
        let _ = loco_orm::raw::execute(stmt).run().on(&db).await;
    }
    run(&db).await?;
    for stmt in [
        "DROP VIEW xjv_plain",
        "DROP MATERIALIZED VIEW xjv_totals",
        "DROP TABLE xjv_items",
        "DELETE FROM schema_migrations WHERE version = '20260101000001'",
    ] {
        loco_orm::raw::execute(stmt).run().on(&db).await?;
    }
    Ok(())
}
