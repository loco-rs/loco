//! Rails `adapters/postgresql/rename_table_test.rb` (bucket pg-rename-table-objects, D1056):
//! `rename_table` also renames the primary key sequence and the primary key index.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::migrate::{Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::raw;

use super::common;
use common::UpOnly;

/// Leave no schema behind: `relations`-style probes elsewhere count relations database-wide.
async fn drop_schema(db: &Db, name: &str) {
    raw::execute(&format!("DROP SCHEMA IF EXISTS {name} CASCADE"))
        .run()
        .on(db)
        .await
        .unwrap();
}

async fn rename(db: &Db, create: fn(&mut Schema)) {
    Migrator::new(
        db,
        Migrations::new().add(1, "create", UpOnly(create)).add(
            2,
            "rename",
            UpOnly(|s| s.rename_table("before_rename", "after_rename")),
        ),
    )
    .up()
    .await
    .unwrap();
}

/// Indexes named `name` in the current schema (the Rails `num_indices_named`).
async fn num_indices_named(db: &Db, name: &str) -> usize {
    raw::query::<(i32,)>(
        "SELECT 1 FROM pg_index JOIN pg_class ON pg_index.indexrelid = pg_class.oid \
         WHERE pg_class.relname = $1 AND pg_class.relnamespace = current_schema()::regnamespace",
    )
    .bind(name.to_owned())
    .all()
    .on(db)
    .await
    .unwrap()
    .len()
}

async fn assert_renames_index(db: &Db, create: fn(&mut Schema)) {
    // Rails creates the table first, then asserts the index count changes across the rename.
    Migrator::new(db, Migrations::new().add(1, "create", UpOnly(create)))
        .up()
        .await
        .unwrap();
    assert_eq!(num_indices_named(db, "before_rename_pkey").await, 1);
    assert_eq!(num_indices_named(db, "after_rename_pkey").await, 0);
    Migrator::new(
        db,
        Migrations::new().add(1, "create", UpOnly(create)).add(
            2,
            "rename",
            UpOnly(|s| s.rename_table("before_rename", "after_rename")),
        ),
    )
    .up()
    .await
    .unwrap();
    assert_eq!(num_indices_named(db, "before_rename_pkey").await, 0);
    assert_eq!(num_indices_named(db, "after_rename_pkey").await, 1);
}

#[tokio::test]
async fn adapters__postgresql__rename_table__renaming_a_table_also_renames_the_primary_key_sequence(
) {
    let Some(db) = common::pg("qr_rt_a").await else {
        return;
    };
    rename(&db, |s| {
        s.create_table("before_rename", |t| {
            t.id();
        });
    })
    .await;
    let (seq,): (String,) =
        raw::query::<(String,)>("SELECT pg_get_serial_sequence('after_rename', 'id')")
            .one()
            .on(&db)
            .await
            .unwrap();
    assert!(seq.ends_with("after_rename_id_seq"), "{seq}");
    drop_schema(&db, "qr_rt_a").await;
}

#[tokio::test]
async fn adapters__postgresql__rename_table__renaming_a_table_also_renames_the_primary_key_index() {
    let Some(db) = common::pg("qr_rt_b").await else {
        return;
    };
    assert_renames_index(&db, |s| {
        s.create_table("before_rename", |t| {
            t.id();
        });
    })
    .await;
    drop_schema(&db, "qr_rt_b").await;
}

#[tokio::test]
async fn adapters__postgresql__rename_table__renaming_a_table_with_uuid_primary_key_and_uuid_generate_v4_default_also_renames_the_primary_key_index(
) {
    let Some(db) = common::pg("qr_rt_c").await else {
        return;
    };
    // `uuid_generate_v4()` is the uuid-ossp extension (trusted since PostgreSQL 13); it is installed
    // once for the database, in `public`, which the test schema's search_path does not see.
    // A previous test may have left it in its own schema (py_pg_rename_table creates it there): install it in `public`.
    raw::execute("DROP EXTENSION IF EXISTS \"uuid-ossp\" CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE EXTENSION IF NOT EXISTS \"uuid-ossp\" SCHEMA public")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_renames_index(&db, |s| {
        s.create_table("before_rename", |t| {
            t.uuid_id().default_sql("public.uuid_generate_v4()");
        });
    })
    .await;
    drop_schema(&db, "qr_rt_c").await;
}

#[tokio::test]
async fn adapters__postgresql__rename_table__renaming_a_table_with_uuid_primary_key_and_gen_random_uuid_default_also_renames_the_primary_key_index(
) {
    let Some(db) = common::pg("qr_rt_d").await else {
        return;
    };
    assert_renames_index(&db, |s| {
        s.create_table("before_rename", |t| {
            t.uuid_id().default_sql("gen_random_uuid()");
        });
    })
    .await;
    drop_schema(&db, "qr_rt_d").await;
}
