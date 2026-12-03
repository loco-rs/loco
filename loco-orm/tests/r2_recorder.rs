//! R2: operations recorded and inverted as one — join tables (`table_name`, column
//! options, `drop_join_table`, the common-prefix name), `add_timestamps` /
//! `remove_timestamps`, and polymorphic `add_morph` / `remove_morph`. SQL on both
//! dialects, and up/down round trips on SQLite and (with `ORM_PG_URL`) Postgres.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

#[path = "w4_support/common.rs"]
mod common;

use common::{dbs, round_trip, snapshot, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{ColumnType, Migrator, RecordedOp};

fn base(s: &mut Schema) {
    s.create_table("comments", |t| {
        t.id();
        t.text("body");
    });
}

/// The statements of migration 2 (`op`) after `base`, on `dialect`.
fn plan(op: fn(&mut Schema), dialect: Dialect) -> Vec<String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let db = rt.block_on(common::sqlite());
    let all = Migrator::new(&db, common::two(F(base), F(op)))
        .plan(Direction::Up, dialect)
        .unwrap();
    let at = all.iter().position(|l| l == "-- 2 op").unwrap();
    all[at + 1..].to_vec()
}

fn plan_down(op: fn(&mut Schema), dialect: Dialect) -> Vec<String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let db = rt.block_on(common::sqlite());
    let m = Migrator::new(&db, common::two(F(base), F(op)));
    rt.block_on(m.up()).unwrap();
    let all = m.plan(Direction::Down, dialect).unwrap();
    let at = all.iter().position(|l| l == "-- 1 base").unwrap();
    all[1..at].to_vec()
}

fn recorded(f: impl FnOnce(&mut Schema)) -> Vec<RecordedOp> {
    let mut s = Schema::new();
    f(&mut s);
    s.recorded()
}

fn reverted(f: impl FnOnce(&mut Schema)) -> Vec<RecordedOp> {
    let mut s = Schema::new();
    s.revert(f);
    s.recorded()
}

// ---------------------------------------------------------------------------
// Join tables

fn catalog(s: &mut Schema) {
    s.join_table("musics", "artists")
        .table_name("catalog")
        .columns(|c| {
            c.null();
        })
        .create(|t| {
            t.index(["artist_id", "music_id"]);
        });
}

#[test]
fn join_table_sql() {
    assert_eq!(
        plan(catalog, Dialect::Postgres),
        [
            r#"CREATE TABLE "catalog" ( "music_id" bigint NULL, "artist_id" bigint NULL )"#,
            r#"CREATE INDEX "index_catalog_on_artist_id_and_music_id" ON "catalog" ("artist_id", "music_id")"#,
        ]
    );
    assert_eq!(
        plan(catalog, Dialect::Sqlite),
        [
            r#"CREATE TABLE "catalog" ( "music_id" bigint NULL, "artist_id" bigint NULL )"#,
            r#"CREATE INDEX "index_catalog_on_artist_id_and_music_id" ON "catalog" ("artist_id", "music_id")"#,
        ]
    );
    assert_eq!(
        plan_down(catalog, Dialect::Postgres),
        [r#"DROP TABLE "catalog""#]
    );
    let prefix: fn(&mut Schema) = |s| s.create_join_table("audio_musics", "audio_artists", |_| {});
    assert_eq!(
        plan(prefix, Dialect::Postgres),
        [
            r#"CREATE TABLE "audio_artists_musics" ( "audio_music_id" bigint NOT NULL, "audio_artist_id" bigint NOT NULL )"#
        ]
    );
    let uuid: fn(&mut Schema) = |s| {
        s.join_table("artists", "musics")
            .columns(|c| {
                c.uuid();
            })
            .create(|_| {});
    };
    assert_eq!(
        plan(uuid, Dialect::Postgres),
        [
            r#"CREATE TABLE "artists_musics" ( "artist_id" uuid NOT NULL, "music_id" uuid NOT NULL )"#
        ]
    );
}

#[test]
fn join_table_records_one_operation() {
    let ops = recorded(catalog);
    let [RecordedOp::CreateJoinTable(spec)] = ops.as_slice() else {
        panic!("{ops:?}");
    };
    assert_eq!(spec.tables, ["musics", "artists"]);
    assert_eq!(spec.table_name.as_deref(), Some("catalog"));
    assert_eq!(spec.table.name, "catalog");
    assert!(spec.table.columns.iter().all(|c| c.null));
    assert_eq!(spec.table.indexes.len(), 1);

    let ops = reverted(catalog);
    assert!(
        matches!(ops.as_slice(), [RecordedOp::DropJoinTable(s)] if s == spec),
        "{ops:?}"
    );
    let ops = reverted(|s| s.drop_join_table("musics", "artists", |_| {}));
    let [RecordedOp::CreateJoinTable(spec)] = ops.as_slice() else {
        panic!("{ops:?}");
    };
    assert_eq!(spec.table.name, "artists_musics");
    assert_eq!(spec.table_name, None);
}

#[tokio::test]
async fn join_table_round_trips() {
    for db in dbs("r2_join").await {
        round_trip(&db, F(base), F(catalog)).await;
        // drop_join_table is reversible: `down` recreates it.
        let m = Migrator::new(
            &db,
            Migrations::new()
                .add(
                    10,
                    "create",
                    F(|s| s.create_join_table("audio_artists", "audio_musics", |_| {})),
                )
                .add(
                    11,
                    "drop",
                    F(|s| s.drop_join_table("audio_artists", "audio_musics", |_| {})),
                ),
        );
        m.up_to(10).await.unwrap();
        let created = snapshot(&db).await;
        assert!(
            created.iter().any(|l| l.contains("audio_artists_musics")),
            "{created:?}"
        );
        m.up().await.unwrap();
        assert!(!snapshot(&db)
            .await
            .iter()
            .any(|l| l.contains("audio_artists_musics")));
        m.down(1).await.unwrap();
        assert_eq!(snapshot(&db).await, created, "{:?}", db.dialect());
        m.down(1).await.unwrap();
    }
}

// ---------------------------------------------------------------------------
// Timestamps

#[test]
fn timestamps_sql() {
    let add: fn(&mut Schema) = |s| {
        s.add_timestamps_with("comments", |c| {
            c.null();
        });
    };
    assert_eq!(
        plan(add, Dialect::Postgres),
        [
            r#"ALTER TABLE "comments" ADD COLUMN "created_at" timestamp(6) with time zone NULL"#,
            r#"ALTER TABLE "comments" ADD COLUMN "updated_at" timestamp(6) with time zone NULL"#,
        ]
    );
    assert_eq!(
        plan_down(add, Dialect::Postgres),
        [
            r#"ALTER TABLE "comments" DROP COLUMN "updated_at""#,
            r#"ALTER TABLE "comments" DROP COLUMN "created_at""#,
        ]
    );
}

#[test]
fn timestamps_record_one_operation() {
    let ops = recorded(|s| s.add_timestamps("comments"));
    let [RecordedOp::AddTimestamps(spec)] = ops.as_slice() else {
        panic!("{ops:?}");
    };
    assert_eq!(spec.table, "comments");
    assert_eq!(spec.created_at.ty, ColumnType::Timestamp);
    assert!(!spec.created_at.null && !spec.updated_at.null);
    let ops = reverted(|s| {
        s.remove_timestamps_with("comments", |c| {
            c.null();
        });
    });
    let [RecordedOp::AddTimestamps(spec)] = ops.as_slice() else {
        panic!("{ops:?}");
    };
    assert!(spec.created_at.null && spec.updated_at.null);
    // remove_timestamps knows the definition, so it is reversible.
    let all = Migrations::new().add(1, "t", F(|s| s.remove_timestamps("comments")));
    all.check_reversible().unwrap();
}

#[tokio::test]
async fn timestamps_round_trip() {
    for db in dbs("r2_timestamps").await {
        round_trip(
            &db,
            F(base),
            F(|s| {
                s.add_timestamps_with("comments", |c| {
                    c.null();
                });
            }),
        )
        .await;
        // remove_timestamps then down restores them.
        let m = Migrator::new(
            &db,
            Migrations::new()
                .add(1, "base", F(base))
                .add(10, "add", F(|s| s.add_timestamps("comments")))
                .add(11, "remove", F(|s| s.remove_timestamps("comments"))),
        );
        m.up_to(10).await.unwrap();
        let with = snapshot(&db).await;
        assert!(with.iter().any(|l| l.contains("|updated_at|")), "{with:?}");
        m.up().await.unwrap();
        assert!(!snapshot(&db).await.iter().any(|l| l.contains("_at|")));
        m.down(1).await.unwrap();
        assert_eq!(snapshot(&db).await, with, "{:?}", db.dialect());
    }
}

// ---------------------------------------------------------------------------
// Polymorphic references

fn morph(s: &mut Schema) {
    s.add_morph("comments", "commentable", |_| {});
}

#[test]
fn morph_sql() {
    assert_eq!(
        plan(morph, Dialect::Postgres),
        [
            r#"ALTER TABLE "comments" ADD COLUMN "commentable_type" varchar NOT NULL"#,
            r#"ALTER TABLE "comments" ADD COLUMN "commentable_id" bigint NOT NULL"#,
            r#"CREATE INDEX "index_comments_on_commentable_type_and_commentable_id" ON "comments" ("commentable_type", "commentable_id")"#,
        ]
    );
    assert_eq!(
        plan_down(morph, Dialect::Postgres),
        [
            r#"DROP INDEX "index_comments_on_commentable_type_and_commentable_id""#,
            r#"ALTER TABLE "comments" DROP COLUMN "commentable_id""#,
            r#"ALTER TABLE "comments" DROP COLUMN "commentable_type""#,
        ]
    );
    let options: fn(&mut Schema) = |s| {
        s.add_morph("comments", "owner", |m| {
            m.uuid().null().type_default("Photo").index(false);
        });
    };
    assert_eq!(
        plan(options, Dialect::Postgres),
        [
            r#"ALTER TABLE "comments" ADD COLUMN "owner_type" varchar NULL DEFAULT 'Photo'"#,
            r#"ALTER TABLE "comments" ADD COLUMN "owner_id" uuid NULL"#,
        ]
    );
}

#[test]
fn morph_records_one_operation() {
    let ops = reverted(morph);
    let [RecordedOp::RemoveMorph(spec)] = ops.as_slice() else {
        panic!("{ops:?}");
    };
    assert_eq!(spec.name, "commentable");
    assert_eq!(spec.type_column.name, "commentable_type");
    assert_eq!(spec.id_column.ty, ColumnType::BigInteger);
    assert_eq!(
        spec.index.as_ref().map(|i| i.columns.clone()),
        Some(vec!["commentable_type".into(), "commentable_id".into()])
    );
    let ops = reverted(|s| s.remove_morph("comments", "commentable", |_| {}));
    assert!(matches!(ops.as_slice(), [RecordedOp::AddMorph(s)] if s == spec));
}

#[tokio::test]
async fn morph_round_trips() {
    for db in dbs("r2_morph").await {
        round_trip(&db, F(base), F(morph)).await;
        let m = Migrator::new(
            &db,
            Migrations::new()
                .add(1, "base", F(base))
                .add(10, "add", F(morph))
                .add(
                    11,
                    "remove",
                    F(|s| s.remove_morph("comments", "commentable", |_| {})),
                ),
        );
        m.up_to(10).await.unwrap();
        let with = snapshot(&db).await;
        m.up().await.unwrap();
        assert!(!snapshot(&db)
            .await
            .iter()
            .any(|l| l.contains("commentable")));
        m.down(1).await.unwrap();
        assert_eq!(snapshot(&db).await, with, "{:?}", db.dialect());
    }
}

// The guide's example (docs/guide/migrations.md §3.4), verbatim.
struct GuideJoinTables;
impl Change for GuideJoinTables {
    fn change(&self, s: &mut Schema) {
        s.create_join_table("books", "authors", |_| {});
        s.join_table("books", "tags")
            .table_name("taggings")
            .columns(|c| {
                c.null();
            })
            .create(|t| {
                t.index(["book_id", "tag_id"]).unique();
            });
        s.add_timestamps("books");
        s.add_morph("books", "owner", |m| {
            m.null();
        });
    }
}

#[tokio::test]
async fn guide_join_tables_example() {
    for db in dbs("r2_guide_join").await {
        round_trip(
            &db,
            F(|s| {
                s.create_table("books", |t| {
                    t.id();
                });
            }),
            GuideJoinTables,
        )
        .await;
    }
}

#[test]
fn foreign_key_and_index_options_are_recorded() {
    let ops = recorded(|s| {
        s.add_foreign_key("comments", "post_id", "posts", "id")
            .deferrable_immediate()
            .validate(false)
            .if_not_exists();
        s.add_foreign_key("comments", "author_id", "authors", "id");
        s.remove_index("comments", "post_id").if_exists();
    });
    let [RecordedOp::AddForeignKey(a), RecordedOp::AddForeignKey(b), RecordedOp::RemoveIndex(i)] =
        ops.as_slice()
    else {
        panic!("{ops:?}");
    };
    assert!(a.deferrable && a.initially_immediate && !a.validate && a.if_exists);
    assert!(!b.deferrable && !b.initially_immediate && b.validate && !b.if_exists);
    assert!(i.if_exists);
}
