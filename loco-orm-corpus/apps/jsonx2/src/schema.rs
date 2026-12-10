//! Migrations and models for the `jsonx2` corpus app.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateJsonx2;

impl Change for CreateJsonx2 {
    fn change(&self, s: &mut Schema) {
        s.create_table("lines", |t| {
            t.id();
            t.string("name").limit(32);
            t.integer("qty");
            t.string("note").limit(32).null();
        });
        s.create_table("samples", |t| {
            t.id();
            t.string("label").limit(32);
            t.big_integer("big");
            t.float("ratio");
            t.decimal("amount", 10, 2).null();
            t.date("born_on");
            t.timestamp("seen_at");
            t.boolean("flag");
        });
        s.create_table("writers", |t| {
            t.id();
            t.string("name").limit(32);
            t.timestamp("joined");
        });
        s.create_table("bios", |t| {
            t.id();
            t.big_integer("writer_id");
            t.string("site").limit(64);
            t.string("motto").limit(64).null();
            t.foreign_key("writer_id", "writers", "id");
        });
        s.create_table("entries", |t| {
            t.id();
            t.big_integer("writer_id");
            t.string("title").limit(64);
            t.text("body").null();
            t.foreign_key("writer_id", "writers", "id");
        });
        s.create_table("remarks", |t| {
            t.id();
            t.big_integer("entry_id");
            t.big_integer("writer_id");
            t.text("body");
            t.integer("rating").null();
            t.foreign_key("entry_id", "entries", "id");
            t.foreign_key("writer_id", "writers", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_jsonx2", CreateJsonx2),
    )
    .up()
    .await
    .expect("migrate");
}

/// The struct declares its fields in an order other than the table's columns (`id, name, qty, note`).
#[derive(serde::Serialize, serde::Deserialize)]
#[model]
pub struct Line {
    pub note: Option<String>,
    pub qty: i32,
    pub id: Id<Line>,
    pub name: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model]
pub struct Sample {
    pub id: Id<Sample>,
    pub label: String,
    pub big: i64,
    pub ratio: f64,
    #[serde(serialize_with = "loco_orm::serializable::decimal_opt")]
    pub amount: Option<Decimal>,
    pub born_on: Date,
    #[serde(serialize_with = "loco_orm::serializable::timestamp")]
    pub seen_at: Timestamp,
    pub flag: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model]
#[has_many(entries: Entry)]
#[has_one(bio: Bio)]
pub struct Writer {
    pub id: Id<Writer>,
    pub name: String,
    #[serde(serialize_with = "loco_orm::serializable::timestamp")]
    pub joined: Timestamp,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model]
#[belongs_to(writer: Writer)]
pub struct Bio {
    pub id: Id<Bio>,
    pub writer_id: Id<Writer>,
    pub site: String,
    pub motto: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model]
#[belongs_to(writer: Writer)]
#[has_many(remarks: Remark)]
pub struct Entry {
    pub id: Id<Entry>,
    pub writer_id: Id<Writer>,
    pub title: String,
    pub body: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model]
#[belongs_to(entry: Entry)]
#[belongs_to(writer: Writer)]
pub struct Remark {
    pub id: Id<Remark>,
    pub entry_id: Id<Entry>,
    pub writer_id: Id<Writer>,
    pub body: String,
    pub rating: Option<i32>,
}
