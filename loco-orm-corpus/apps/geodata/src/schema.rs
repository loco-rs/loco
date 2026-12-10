//! Geodata (XF, D1837): `regions` runs on both dialects; `sites` (arrays, inet, cidr, uuid, jsonb, a
//! native enum) comes from a second migration that only runs on PostgreSQL.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::pg::*;
use loco_orm::prelude::*;

pub struct CreateGeodata;

impl Change for CreateGeodata {
    fn change(&self, s: &mut Schema) {
        s.create_table("regions", |t| {
            t.id();
            t.string("name").limit(40);
            t.enum_text("kind", ["city", "park", "lake", "peak"]);
            t.integer("pop");
            t.json("meta").null();
        });
    }
}

pub struct CreateGeodataPg;

impl Change for CreateGeodataPg {
    fn change(&self, s: &mut Schema) {
        s.create_enum("geo_mood", ["calm", "busy", "closed"]);
        s.create_table("sites", |t| {
            t.id();
            t.big_integer("region_id");
            t.string("label").limit(32);
            t.array("tags", |e| {
                e.text();
            });
            t.array("scores", |e| {
                e.integer();
            });
            t.inet("addr");
            t.cidr("net");
            t.uuid("token");
            t.json("attrs");
            t.enum_native("mood", "geo_mood");
            t.foreign_key("region_id", "regions", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    let mut m = Migrations::new().add(20261210000001, "create_geodata", CreateGeodata);
    if db.dialect() == Dialect::Postgres {
        m = m.add(20261210000002, "create_geodata_pg", CreateGeodataPg);
    }
    Migrator::new(db, m).up().await.expect("migrate");
}

#[db_enum(text)]
pub enum Kind {
    City,
    Park,
    Lake,
    Peak,
}

#[model]
#[has_many(sites: Site)]
pub struct Region {
    pub id: Id<Region>,
    pub name: String,
    pub kind: Kind,
    pub pop: i32,
    pub meta: Option<Json<serde_json::Value>>,
}

#[db_enum(native = "geo_mood")]
pub enum Mood {
    Calm,
    Busy,
    Closed,
}

/// PostgreSQL only.
#[model]
#[belongs_to(region: Region)]
pub struct Site {
    pub id: Id<Site>,
    pub region_id: Id<Region>,
    pub label: String,
    pub tags: Vec<String>,
    pub scores: Vec<i32>,
    pub addr: Inet,
    pub net: Cidr,
    pub token: Uuid,
    pub attrs: Json<serde_json::Value>,
    pub mood: Mood,
}
