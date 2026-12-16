//! Migrations (Loco owns the schema) and the models for the observatory corpus app.
//!
//! `stations` and `samples` run on both dialects. The PostgreSQL-only part (`windows` with a
//! `tstzrange` span and a `numrange` band, `station_tags` with `hstore`, `jsonb` and `point`, and a
//! BRIN index on `samples.taken_at`) comes from a second migration that only runs on PostgreSQL.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::pg::*;
use loco_orm::prelude::*;
use rust_decimal::Decimal;

pub struct CreateObservatory;

impl Change for CreateObservatory {
    fn change(&self, s: &mut Schema) {
        s.create_table("stations", |t| {
            t.id();
            t.string("code").limit(16);
            t.string("name").limit(64);
            t.string("kind").limit(16);
            t.timestamp("installed_at");
            t.unique("code");
        });
        s.create_table("samples", |t| {
            t.id();
            t.big_integer("station_id");
            t.string("metric").limit(16);
            t.decimal("value", 12, 3);
            t.timestamp("taken_at");
            t.jsonb("meta").null();
            t.unique(&["station_id", "metric", "taken_at"][..]);
            t.foreign_key("station_id", "stations", "id");
        });
    }
}

pub struct CreateObservatoryPg;

impl Change for CreateObservatoryPg {
    fn change(&self, s: &mut Schema) {
        s.enable_extension("hstore");
        s.create_table("windows", |t| {
            t.id();
            t.big_integer("station_id");
            t.string("label").limit(32);
            t.tstzrange("span");
            t.numrange("band");
            t.integer("n").null();
            t.decimal("total", 14, 3).null();
            t.foreign_key("station_id", "stations", "id");
        });
        s.create_table("station_tags", |t| {
            t.big_integer("station_id");
            t.hstore("labels");
            t.jsonb("attrs");
            t.point("loc");
            t.primary_key(["station_id"]);
            t.foreign_key("station_id", "stations", "id");
        });
        s.add_index("samples", "taken_at").using("brin");
    }
}

pub async fn migrate(db: &Db) {
    let mut m = Migrations::new().add(20260601000001, "create_observatory", CreateObservatory);
    if db.dialect() == Dialect::Postgres {
        m = m.add(20260601000002, "create_observatory_pg", CreateObservatoryPg);
    }
    Migrator::new(db, m).up().await.expect("migrate");
}

#[model]
pub struct Station {
    pub id: Id<Station>,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub installed_at: Timestamp,
}

#[model]
pub struct Sample {
    pub id: Id<Sample>,
    pub station_id: Id<Station>,
    pub metric: String,
    pub value: Decimal,
    pub taken_at: Timestamp,
    pub meta: Option<Json<serde_json::Value>>,
}

/// PostgreSQL only: an observation window over time (`tstzrange`) and a reading band (`numrange`,
/// whose upper bound may be infinity).
#[model(table_name = "windows")]
pub struct Bucket {
    pub id: Id<Bucket>,
    pub station_id: Id<Station>,
    pub label: String,
    pub span: PgRange<Timestamp>,
    pub band: PgRange<Infinitable<Decimal>>,
    pub n: Option<i32>,
    pub total: Option<Decimal>,
}

/// PostgreSQL only: free-form labels (`hstore`), structured attributes (`jsonb`) and a position.
#[model(table_name = "station_tags")]
pub struct StationTag {
    #[primary_key]
    pub station_id: Id<Station>,
    pub labels: Hstore,
    pub attrs: Json<serde_json::Value>,
    pub loc: Point,
}
