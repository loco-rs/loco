//! `rename_table` on PostgreSQL also renames the primary key's sequence and index (unit PY,
//! D671): Rails `adapters/postgresql/rename_table_test.rb`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::F;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::raw;

async fn clean(db: &Db) {
    for t in ["before_rename", "after_rename"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

async fn migrate(db: &Db, version: i64, f: F) {
    raw::execute(&format!(
        "DELETE FROM schema_migrations WHERE version = '{version}'"
    ))
    .run()
    .on(db)
    .await
    .ok();
    Migrator::new(db, Migrations::new().add(version, "m", f))
        .up()
        .await
        .unwrap();
}

async fn relations(db: &Db, name: &str) -> i64 {
    raw::query::<(i64,)>(&format!(
        "SELECT count(*) FROM pg_class WHERE relname = '{name}' AND relkind IN ('i', 'S') \
         AND relnamespace = current_schema()::regnamespace"
    ))
    .one()
    .on(db)
    .await
    .unwrap()
    .0
}

#[tokio::test]
async fn rename_table_renames_pk_objects_on_postgres() {
    let Ok(url) = crate::common::pg_server_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("CREATE EXTENSION IF NOT EXISTS pgcrypto")
        .run()
        .on(&db)
        .await
        .unwrap();
    // An install left in `public` is not on this test's search_path: start from none, so the
    // extension is created in the test schema.
    raw::execute("DROP EXTENSION IF EXISTS \"uuid-ossp\" CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE EXTENSION IF NOT EXISTS \"uuid-ossp\"")
        .run()
        .on(&db)
        .await
        .unwrap();

    // The sequence and the index of a bigint identity key.
    clean(&db).await;
    migrate(
        &db,
        20_240_301_000_001,
        F(|s| {
            s.create_table("before_rename", |t| {
                t.id();
            });
            s.rename_table("before_rename", "after_rename");
        }),
    )
    .await;
    assert_eq!(relations(&db, "after_rename_id_seq").await, 1);
    assert_eq!(relations(&db, "before_rename_id_seq").await, 0);
    assert_eq!(relations(&db, "after_rename_pkey").await, 1);
    assert_eq!(relations(&db, "before_rename_pkey").await, 0);
    // The renamed sequence still feeds the key.
    raw::execute("INSERT INTO after_rename DEFAULT VALUES")
        .run()
        .on(&db)
        .await
        .unwrap();

    // The inverse renames them back.
    migrate(
        &db,
        20_240_301_000_002,
        F(|s| s.rename_table("after_rename", "before_rename")),
    )
    .await;
    assert_eq!(relations(&db, "before_rename_id_seq").await, 1);
    assert_eq!(relations(&db, "before_rename_pkey").await, 1);
    assert_eq!(relations(&db, "after_rename_pkey").await, 0);

    // A uuid key with each default expression: the index follows, there is no sequence.
    for (i, default) in ["uuid_generate_v4()", "gen_random_uuid()"]
        .into_iter()
        .enumerate()
    {
        clean(&db).await;
        raw::execute(&format!(
            "CREATE TABLE before_rename (id uuid PRIMARY KEY DEFAULT {default})"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        migrate(
            &db,
            20_240_301_000_010 + i64::try_from(i).unwrap(),
            F(|s| s.rename_table("before_rename", "after_rename")),
        )
        .await;
        assert_eq!(relations(&db, "before_rename_pkey").await, 0);
        assert_eq!(relations(&db, "after_rename_pkey").await, 1);
    }

    // A table with no primary key renames without error.
    clean(&db).await;
    raw::execute("CREATE TABLE before_rename (a int)")
        .run()
        .on(&db)
        .await
        .unwrap();
    migrate(
        &db,
        20_240_301_000_020,
        F(|s| s.rename_table("before_rename", "after_rename")),
    )
    .await;
    clean(&db).await;
}
