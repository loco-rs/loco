//! Migrations and models. PostgreSQL-only types live inside `s.on(Dialect::Postgres, ..)`; SQLite
//! has only `devices`, so every type step prints `{"n_a":"sqlite"}` there.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::pg::{Cidr, Inet, Money, PgInterval, PgRange};
use loco_orm::prelude::*;

pub struct CreatePgtypes;

impl Change for CreatePgtypes {
    fn change(&self, s: &mut Schema) {
        s.create_table("devices", |t| {
            t.id();
            t.string("name").limit(32);
        });
        s.on(Dialect::Postgres, |s| {
            s.enable_extension("btree_gist");
            s.create_enum("mood", ["sad", "ok", "happy"]);
            s.create_table("entries", |t| {
                t.id();
                t.string("label").limit(32);
                t.enum_native("mood", "mood").null();
                t.array("tags", |e| {
                    e.text();
                });
                t.array("scores", |e| {
                    e.integer();
                });
                t.array("moods", |e| {
                    e.enum_native("mood");
                });
            });
            s.create_table("stays", |t| {
                t.id();
                t.integer("room");
                t.daterange("during");
                t.int4range("guests");
            });
            s.execute(
                "ALTER TABLE stays ADD CONSTRAINT stays_no_overlap \
                 EXCLUDE USING gist (room WITH =, during WITH &&)",
            );
            s.create_table("timings", |t| {
                t.id();
                t.string("label").limit(32);
                t.interval("span");
            });
            s.create_table("prices", |t| {
                t.id();
                t.string("label").limit(32);
                t.money("cost");
            });
            s.create_table("inet_masks", |t| {
                t.id();
                t.inet("addr");
            });
            s.create_table("hosts", |t| {
                t.id();
                t.string("label").limit(32);
                t.inet("addr");
                t.cidr("net");
            });
        });
    }
}

/// Second migration: a value added to the enum, another renamed (neither can run in the
/// transaction that uses it, so they get their own).
pub struct EvolveMood;

impl Change for EvolveMood {
    fn change(&self, s: &mut Schema) {
        s.on(Dialect::Postgres, |s| {
            s.add_enum_value("mood", "ecstatic");
            s.rename_enum_value("mood", "ok", "fine");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new()
            .add(20260301000001, "create_pgtypes", CreatePgtypes)
            .add(20260301000002, "evolve_mood", EvolveMood),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Device {
    pub id: i64,
    pub name: String,
}

#[db_enum(native = "mood")]
pub enum Mood {
    Sad,
    Fine,
    Happy,
    Ecstatic,
}

#[model]
pub struct Entry {
    pub id: i64,
    pub label: String,
    pub mood: Option<Mood>,
    pub tags: Vec<String>,
    pub scores: Vec<i32>,
    pub moods: Vec<Mood>,
}

#[model]
pub struct Stay {
    pub id: i64,
    pub room: i32,
    pub during: PgRange<chrono::NaiveDate>,
    pub guests: PgRange<i32>,
}

#[model]
pub struct Timing {
    pub id: i64,
    pub label: String,
    pub span: PgInterval,
}

#[model]
pub struct Price {
    pub id: i64,
    pub label: String,
    pub cost: Money,
}

#[model]
pub struct Host {
    pub id: i64,
    pub label: String,
    pub addr: Inet,
    pub net: Cidr,
}

#[model]
pub struct InetMask {
    pub id: i64,
    pub addr: Inet,
}
