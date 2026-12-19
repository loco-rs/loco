//! Datetimex (D2402): instants in `datetime` and `timestamptz` columns, dates, times of day, PostgreSQL infinity.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;

pub struct CreateStamps;

impl Change for CreateStamps {
    fn change(&self, s: &mut Schema) {
        s.create_table("stamps", |t| {
            t.id();
            t.string("name").limit(20);
            t.datetime("plain").precision(6).null();
            t.datetime("plain3").precision(3).null();
            t.datetime("plain0").precision(0).null();
            t.timestamp("zoned").precision(6).null();
            t.timestamp("zoned3").precision(3).null();
            t.timestamp("zoned0").precision(0).null();
            t.date("day").null();
            t.time("clock").precision(6).null();
        });
    }
}

/// PostgreSQL only: columns that can hold `infinity`.
pub struct CreateLimits;

impl Change for CreateLimits {
    fn change(&self, s: &mut Schema) {
        s.create_table("limits", |t| {
            t.id();
            t.string("name").limit(20);
            t.date("day").null();
            t.datetime("plain").null();
            t.timestamp("zoned").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    let mut m = Migrations::new().add(20261210000008, "create_stamps", CreateStamps);
    if db.dialect() == loco_orm::Dialect::Postgres {
        m = m.add(20261210000009, "create_limits", CreateLimits);
    }
    Migrator::new(db, m).up().await.expect("migrate");
}

#[model]
pub struct Stamp {
    pub id: Id<Stamp>,
    pub name: String,
    pub plain: Option<NaiveDateTime>,
    #[column(precision = 3)]
    pub plain3: Option<NaiveDateTime>,
    #[column(precision = 0)]
    pub plain0: Option<NaiveDateTime>,
    pub zoned: Option<Timestamp>,
    #[column(precision = 3)]
    pub zoned3: Option<Timestamp>,
    #[column(precision = 0)]
    pub zoned0: Option<Timestamp>,
    pub day: Option<Date>,
    #[column(precision = 6)]
    pub clock: Option<Time>,
}

#[model(table_name = "limits")]
pub struct Limit {
    pub id: Id<Limit>,
    pub name: String,
    pub day: Option<Infinitable<Date>>,
    pub plain: Option<Infinitable<NaiveDateTime>>,
    pub zoned: Option<Infinitable<Timestamp>>,
}
