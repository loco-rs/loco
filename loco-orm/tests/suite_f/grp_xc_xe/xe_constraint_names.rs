//! Constraint names as Rails 8.1 computes them (unit XE, D1854). A check keeps the name it is given; an unnamed one is
//! `chk_rails_<first 10 hex of SHA-256("<table>_<expression>_chk")>` (abstract/schema_statements.rb:1855-1863); an
//! unnamed foreign key is `fk_rails_<first 10 hex of SHA-256("<table>_<columns joined by _and_>_fk")>` (:1810-1818).
//! SQLite always, Postgres when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("xe_cn_accounts", |t| {
            t.id();
        });
        s.create_table("xe_cn_posts", |t| {
            t.id();
            t.bigint("account_id");
            t.integer("views").default(0);
            t.check_constraint("posts_views_nonneg", "views >= 0");
            t.check_constraint("", "views >= 0");
            t.foreign_key("xe_cn_accounts").column("account_id");
        });
        s.create_table("xe_cn_pairs", |t| {
            t.bigint("a");
            t.bigint("b");
            t.primary_key(["a", "b"]);
        });
        s.create_table("xe_cn_links", |t| {
            t.bigint("post_id");
            t.bigint("tag_id");
            t.unique(["post_id", "tag_id"]);
        });
        s.add_foreign_key("xe_cn_links", "xe_cn_pairs")
            .column(["post_id", "tag_id"])
            .primary_key(["a", "b"]);
    }
}

async fn run(db: &Db) -> Result<()> {
    Migrator::new(db, Migrations::new().add(1, "create", Create))
        .up()
        .await?;
    let schema = db.schema();
    assert!(
        schema
            .check_constraint_name_exists("xe_cn_posts", "posts_views_nonneg")
            .await?
    );
    assert!(
        schema
            .check_constraint_name_exists("xe_cn_posts", "chk_rails_adeab6bb4d")
            .await?
    );
    // SQLite does not name an inline foreign key yet (D1854 step 3).
    if db.dialect() != loco_orm::Dialect::Postgres {
        return Ok(());
    }
    assert!(
        schema
            .foreign_key_name_exists("xe_cn_posts", "fk_rails_362e7a4ac4")
            .await?
    );
    assert!(
        schema
            .foreign_key_name_exists("xe_cn_links", "fk_rails_2e235db894")
            .await?
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    run(&Db::connect("sqlite::memory:").await?).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xe_constraint_names: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for t in [
        "xe_cn_links",
        "xe_cn_pairs",
        "xe_cn_posts",
        "xe_cn_accounts",
    ] {
        loco_orm::raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(&db)
            .await?;
    }
    loco_orm::raw::execute("DELETE FROM schema_migrations WHERE version = '1'")
        .run()
        .on(&db)
        .await
        .ok();
    run(&db).await?;
    for t in [
        "xe_cn_links",
        "xe_cn_pairs",
        "xe_cn_posts",
        "xe_cn_accounts",
    ] {
        loco_orm::raw::execute(&format!("DROP TABLE {t}"))
            .run()
            .on(&db)
            .await?;
    }
    loco_orm::raw::execute("DELETE FROM schema_migrations WHERE version = '1'")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
