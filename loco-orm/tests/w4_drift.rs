//! W4: `db.check_schema::<M>()` (SPEC §7.7) — a model against the migrated table,
//! on SQLite and Postgres.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use common::{dbs, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{DriftKind, Migrator};
use loco_orm::prelude::*;

#[model(table = "w4d_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub bio: Option<String>,
    #[column(default)]
    pub rank: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "w4d_bad")]
pub struct Bad {
    pub id: Id<Bad>,
    pub name: Option<String>,
    pub votes: String,
    pub missing: i32,
    #[column(default)]
    pub score: i32,
}

#[model(table = "w4d_nokey")]
pub struct NoKey {
    pub id: Id<NoKey>,
    pub label: String,
}

#[model(table = "w4d_absent")]
pub struct Absent {
    pub id: Id<Absent>,
}

fn schema(s: &mut Schema) {
    s.create_table("w4d_authors", |t| {
        t.id();
        t.string("name").limit(50);
        t.text("bio").null();
        t.integer("rank").default(0);
        t.timestamps();
    });
    s.create_table("w4d_bad", |t| {
        t.id();
        t.string("name");
        t.integer("votes");
        t.integer("score");
        t.string("extra");
        t.string("spare").null();
    });
    s.create_table("w4d_nokey", |t| {
        t.big_integer("id");
        t.string("label");
    });
}

#[tokio::test]
async fn models_against_tables() {
    for db in dbs("w4_drift").await {
        Migrator::new(&db, Migrations::new().add(1, "schema", F(schema)))
            .up()
            .await
            .unwrap();
        assert_eq!(db.check_schema::<Author>().await.unwrap(), []);

        let absent = db.check_schema::<Absent>().await.unwrap();
        assert_eq!(absent.len(), 1);
        assert_eq!(absent[0].kind, DriftKind::MissingTable);
        assert_eq!(absent[0].column, None);

        let bad = db.check_schema::<Bad>().await.unwrap();
        let kinds: Vec<(&str, DriftKind)> = bad
            .iter()
            .map(|d| (d.column.as_deref().unwrap_or(""), d.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("name", DriftKind::NullabilityMismatch),
                ("votes", DriftKind::TypeMismatch),
                ("missing", DriftKind::MissingColumn),
                ("score", DriftKind::DefaultMismatch),
                ("extra", DriftKind::ExtraColumn),
                ("spare", DriftKind::ExtraColumn),
            ],
            "{bad:#?}"
        );
        assert!(bad[4].detail.contains("inserts will fail"));
        assert!(bad[5].detail.contains("harmless"));
        assert!(bad.iter().all(|d| d.table == "w4d_bad"));

        let nokey = db.check_schema::<NoKey>().await.unwrap();
        assert!(
            nokey
                .iter()
                .any(|d| d.kind == DriftKind::KeyMismatch && d.column.as_deref() == Some("id")),
            "{nokey:#?}"
        );
    }
}
