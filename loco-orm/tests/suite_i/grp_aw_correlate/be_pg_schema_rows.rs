//! Rails `postgresql/schema_test.rb` rows for schema DDL and schema-qualified tables (D2030):
//! `create_schema` (plain, `force`, `if_not_exists`, both is an error), `drop_schema`
//! (`if_exists`), `rename_schema`, and `rename_table` / `rename_index` / `remove_index` /
//! foreign keys / join tables on `schema.table` names. PostgreSQL only (`ORM_PG_URL`).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::{raw, Db, Reflect};

async fn up(db: &Db, version: i64, f: fn(&mut Schema)) -> loco_orm::Result<()> {
    Migrator::new(db, Migrations::new().add(version, "m", F(f)))
        .timestamped_migrations(false)
        .up()
        .await
        .map(|_| ())
}

async fn names(db: &Db) -> Vec<String> {
    db.schema().schema_names().await.unwrap()
}

async fn count(db: &Db, sql: &str) -> i64 {
    let rows = raw::select_all(&format!("SELECT count(*) AS n FROM ({sql}) q"))
        .run()
        .on(db)
        .await
        .unwrap();
    match rows.first().unwrap().get("n") {
        Some(raw::Cast::Int(n)) => *n,
        other => panic!("count was {other:?}"),
    }
}

#[tokio::test]
async fn schema_ddl_rows() {
    let Some(db) = common::pg("be_pg_schema_rows").await else {
        return;
    };
    for s in ["be_s3", "be_s4", "be_some", "be_music"] {
        raw::execute(&format!("DROP SCHEMA IF EXISTS {s} CASCADE"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }

    // test_create_schema, then test_raise_create_schema_with_existing_schema.
    up(&db, 1, |s| s.create_schema("be_s3")).await.unwrap();
    assert!(names(&db).await.contains(&"be_s3".to_owned()));
    assert!(up(&db, 2, |s| s.create_schema("be_s3")).await.is_err());

    // test_force_create_schema: the schema is dropped and made again.
    raw::execute("CREATE TABLE be_s3.keep (id int)")
        .run()
        .on(&db)
        .await
        .unwrap();
    up(&db, 3, |s| s.create_schema_force("be_s3"))
        .await
        .unwrap();
    assert!(names(&db).await.contains(&"be_s3".to_owned()));
    assert!(db
        .schema()
        .tables()
        .await
        .unwrap()
        .iter()
        .all(|t| t != "be_s3.keep"));

    // test_create_schema_if_not_exists: an existing schema is left alone.
    up(&db, 4, |s| s.create_schema_if_not_exists("be_s3"))
        .await
        .unwrap();
    // test_create_schema_raises_if_both_force_and_if_not_exists_provided.
    let both = up(&db, 5, |s| s.create_schema_with("be_s3", true, true)).await;
    assert!(both
        .unwrap_err()
        .to_string()
        .contains("cannot be used simultaneously"));

    // test_rename_schema / _with_nonexisting_schema / _with_existing_target_name.
    up(&db, 6, |s| s.rename_schema("be_s3", "be_s4"))
        .await
        .unwrap();
    let n = names(&db).await;
    assert!(!n.contains(&"be_s3".to_owned()) && n.contains(&"be_s4".to_owned()));
    assert!(up(&db, 7, |s| s
        .rename_schema("be_idontexist", "be_neitherdoi"))
    .await
    .is_err());
    up(&db, 8, |s| s.create_schema("be_s3")).await.unwrap();
    assert!(up(&db, 9, |s| s.rename_schema("be_s3", "be_s4"))
        .await
        .is_err());

    // test_drop_schema / _if_exists / _with_nonexisting_schema.
    up(&db, 10, |s| s.drop_schema("be_s3")).await.unwrap();
    assert!(!names(&db).await.contains(&"be_s3".to_owned()));
    assert!(up(&db, 11, |s| s.drop_schema("be_idontexist"))
        .await
        .is_err());
    up(&db, 12, |s| s.drop_schema_if_exists("be_idontexist"))
        .await
        .unwrap();
    up(&db, 13, |s| s.create_schema("be_some")).await.unwrap();
    up(&db, 14, |s| s.drop_schema_if_exists("be_some"))
        .await
        .unwrap();
    assert!(!names(&db).await.contains(&"be_some".to_owned()));

    // Tables on `schema.table` names: rename_table, rename_index, remove_index, foreign keys
    // within and across schemas, and a join table (test_rename_table, test_rename_index,
    // test_remove_index_when_schema_specified, test_create_foreign_key_*, test_create_join_table).
    up(&db, 20, |s| {
        s.create_schema("be_music");
        s.create_table("be_music.albums", |t| {
            t.id();
            t.string("title");
        });
        s.create_table("be_music.songs", |t| {
            t.id();
            t.string("name");
            t.references("album", "be_music.albums").foreign_key(true);
        });
        s.add_index("be_music.songs", "name").name("be_songs_name");
    })
    .await
    .unwrap();
    assert_eq!(
        count(&db, "SELECT 1 FROM pg_indexes WHERE schemaname = 'be_music' AND indexname = 'be_songs_name'").await,
        1
    );
    up(&db, 21, |s| {
        s.rename_index("be_music.songs", "be_songs_name", "be_songs_name2");
    })
    .await
    .unwrap();
    assert_eq!(
        count(&db, "SELECT 1 FROM pg_indexes WHERE schemaname = 'be_music' AND indexname = 'be_songs_name2'").await,
        1
    );
    up(&db, 22, |s| {
        s.remove_index("be_music.songs", "name")
            .name("be_songs_name2");
    })
    .await
    .unwrap();
    assert_eq!(
        count(&db, "SELECT 1 FROM pg_indexes WHERE schemaname = 'be_music' AND tablename = 'songs' AND indexname LIKE 'be_songs%'").await,
        0
    );
    up(&db, 23, |s| {
        s.rename_table("be_music.songs", "be_music.tracks");
    })
    .await
    .unwrap();
    assert_eq!(
        count(
            &db,
            "SELECT 1 FROM pg_tables WHERE schemaname = 'be_music' AND tablename = 'tracks'"
        )
        .await,
        1
    );
    // The key to albums survives the rename and refers across the schema qualifier.
    assert_eq!(
        count(&db, "SELECT 1 FROM pg_constraint c JOIN pg_class t ON t.oid = c.conrelid WHERE t.relname = 'tracks' AND c.contype = 'f'").await,
        1
    );
    up(&db, 24, |s| {
        s.create_join_table("be_music.albums", "be_music.tracks", |_| {});
    })
    .await
    .unwrap();
    raw::execute("DROP SCHEMA be_music CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP SCHEMA IF EXISTS be_s4 CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
}

/// `test_with_uppercase_index_name`, `test_remove_index_when_schema_specified`,
/// `test_create_foreign_key_same_schema` / `_different_schemas`, `test_proper_encoding_of_table_name`
/// and `test_prepared_statements_with_multiple_schemas`.
#[tokio::test]
async fn qualified_index_fk_and_search_path_rows() {
    let Some(db) = common::pg("be_pg_schema_rows2").await else {
        return;
    };
    for s in ["be_q1", "be_q2"] {
        raw::execute(&format!("DROP SCHEMA IF EXISTS {s} CASCADE"))
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute(&format!("CREATE SCHEMA {s}"))
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute(&format!(
            "CREATE TABLE {s}.things (id serial primary key, name text)"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
    }
    let has = |db: &Db, schema: &'static str| {
        let sql = format!(
            "SELECT 1 FROM pg_indexes WHERE schemaname = '{schema}' AND indexname = 'things_Index'"
        );
        let db = db.clone();
        async move { count(&db, &sql).await }
    };

    // Uppercase index name, removed through the search_path-less qualified table.
    raw::execute(r#"CREATE INDEX "things_Index" ON be_q1.things (name)"#)
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(has(&db, "be_q1").await, 1);
    up(&db, 1, |s| {
        s.remove_index("be_q1.things", ["name"])
            .name("things_Index");
    })
    .await
    .unwrap();
    assert_eq!(has(&db, "be_q1").await, 0);

    // Same, with the index name carrying the schema (`test_schema.things_Index`).
    raw::execute(r#"CREATE INDEX "things_Index" ON be_q2.things (name)"#)
        .run()
        .on(&db)
        .await
        .unwrap();
    up(&db, 2, |s| {
        s.remove_index("be_q2.things", ["name"])
            .name("be_q2.things_Index");
    })
    .await
    .unwrap();
    assert_eq!(has(&db, "be_q2").await, 0);

    // Foreign keys: same schema and across schemas.
    up(&db, 3, |s| {
        s.create_table("be_q1.posts", |t| {
            t.id();
            t.references("thing", "be_q1.things").foreign_key(true);
        });
        s.create_table("be_q2.posts", |t| {
            t.id();
            t.references("thing", "be_q1.things").foreign_key(true);
        });
    })
    .await
    .unwrap();
    for s in ["be_q1", "be_q2"] {
        let n = count(
            &db,
            &format!(
                "SELECT 1 FROM pg_constraint c JOIN pg_class r ON r.oid = c.conrelid \
                 JOIN pg_namespace n ON n.oid = r.relnamespace \
                 WHERE c.contype = 'f' AND n.nspname = '{s}' AND r.relname = 'posts' \
                 AND c.confrelid = 'be_q1.things'::regclass"
            ),
        )
        .await;
        assert_eq!(n, 1, "fk from {s}.posts");
    }

    // Quoted table-name encoding.
    for (given, want) in [
        ("table_name", r#""table_name""#),
        (r#""table.name""#, r#""table.name""#),
        ("schema_name.table_name", r#""schema_name"."table_name""#),
        (
            r#"schema_name."table.name""#,
            r#""schema_name"."table.name""#,
        ),
        (
            r#""schema.name".table_name"#,
            r#""schema.name"."table_name""#,
        ),
        (
            r#""schema.name"."table.name""#,
            r#""schema.name"."table.name""#,
        ),
    ] {
        assert_eq!(raw::quoting::quote_table_name(given), want, "{given}");
    }

    // Prepared statements keep resolving the table as search_path moves between schemas
    // (one transaction per schema, so the SET LOCAL and the statements share a connection).
    for s in ["be_q1", "be_q2"] {
        let n = db
            .transaction(async |tx| {
                raw::execute(&format!("SET LOCAL search_path TO {s}"))
                    .run()
                    .on(tx)
                    .await?;
                raw::execute("INSERT INTO things (name) VALUES ('x')")
                    .run()
                    .on(tx)
                    .await?;
                let rows = raw::select_all("SELECT count(*) AS n FROM things WHERE name = 'x'")
                    .run()
                    .on(tx)
                    .await?;
                Ok::<_, loco_orm::Error>(match rows.first().unwrap().get("n") {
                    Some(raw::Cast::Int(n)) => *n,
                    other => panic!("count was {other:?}"),
                })
            })
            .await
            .unwrap();
        assert_eq!(n, 1, "{s}");
    }
}
