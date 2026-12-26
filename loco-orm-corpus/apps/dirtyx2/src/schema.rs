//! Dirtyx2 (D2802): one table of notes with a column of each kind dirty tracking compares differently.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use rust_decimal::Decimal;

pub struct CreateNotes;

impl Change for CreateNotes {
    fn change(&self, s: &mut Schema) {
        s.create_table("notes", |t| {
            t.id();
            t.string("title").limit(30).null();
            t.text("body");
            t.integer("score");
            t.float("ratio");
            t.decimal("price", 8, 2);
            t.json("meta").null();
            t.json("list").null();
            t.boolean("done").null();
            t.date("due").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000080, "create_notes", CreateNotes),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Note {
    pub id: Id<Note>,
    pub title: Option<String>,
    pub body: String,
    pub score: i32,
    pub ratio: f64,
    #[column(decimal(8, 2))]
    pub price: Decimal,
    pub meta: Option<Json<serde_json::Value>>,
    pub list: Option<Json<serde_json::Value>>,
    pub done: Option<bool>,
    pub due: Option<Date>,
}
