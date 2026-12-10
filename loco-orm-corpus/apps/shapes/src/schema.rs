//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateShapes;

impl Change for CreateShapes {
    fn change(&self, s: &mut Schema) {
        s.create_table("words", |t| {
            t.id();
            t.string("name").limit(255);
            t.string("alt").limit(255).null();
            t.text("body").null();
        });
        s.create_table("nums", |t| {
            t.id();
            t.string("tag").limit(16);
            t.small_integer("tiny").default(0);
            t.integer("mid").null();
            t.big_integer("big").null();
            t.decimal("amt", 18, 6).null();
            t.decimal("wide", 28, 10).null();
            t.double("d").null();
            t.float("r").null();
        });
        s.create_table("moments", |t| {
            t.id();
            t.string("tag").limit(16);
            t.timestamp("at").null();
            t.datetime("local").null();
            t.date("on_date").null();
            t.time("tod").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_shapes", CreateShapes),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Word {
    pub id: Id<Word>,
    pub name: String,
    pub alt: Option<String>,
    pub body: Option<String>,
}

#[model]
pub struct Num {
    pub id: Id<Num>,
    pub tag: String,
    pub tiny: i16,
    pub mid: Option<i32>,
    pub big: Option<i64>,
    #[column(decimal(18, 6))]
    #[column(decimal(18, 6))]
    pub amt: Option<Decimal>,
    #[column(decimal(28, 10))]
    #[column(decimal(28, 10))]
    pub wide: Option<Decimal>,
    pub d: Option<f64>,
    pub r: Option<f32>,
}

#[model]
pub struct Moment {
    pub id: Id<Moment>,
    pub tag: String,
    pub at: Option<Timestamp>,
    pub local: Option<NaiveDateTime>,
    pub on_date: Option<Date>,
    pub tod: Option<Time>,
}
