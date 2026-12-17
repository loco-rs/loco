//! Migrations and models: STI over `staff` with namespaced stored names, a plain `type` on `notes`.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateInheritance2;

impl Change for CreateInheritance2 {
    fn change(&self, s: &mut Schema) {
        s.create_table("staff", |t| {
            t.id();
            t.string("type").limit(32).null();
            t.string("name").limit(32);
            t.integer("level");
        });
        s.create_table("notes", |t| {
            t.id();
            t.string("type").limit(32);
            t.string("body").limit(32);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000021, "create_inheritance2", CreateInheritance2),
    )
    .up()
    .await
    .expect("migrate");
}

/// The stored class names: namespaced ones are stored in full (Rails `store_full_sti_class`).
#[db_enum]
pub enum Kind {
    #[stored("Worker")]
    Worker,
    #[stored("Admin::Boss")]
    Boss,
    #[stored("Admin::Director")]
    Director,
}

#[model(table_name = "staff", sti(column = r#type))]
pub struct Employee {
    pub id: Id<Employee>,
    pub r#type: Option<Kind>,
    pub name: String,
    pub level: i32,
}

#[model(table_name = "staff", sti(column = r#type, kinds = [Kind::Worker]))]
pub struct Worker {
    pub id: Id<Worker>,
    pub r#type: Kind,
    pub name: String,
    pub level: i32,
}

/// `Admin::Boss`; `Admin::Director < Admin::Boss` is a boss too.
#[model(table_name = "staff", sti(column = r#type, kinds = [Kind::Boss, Kind::Director]))]
pub struct Boss {
    pub id: Id<Boss>,
    pub r#type: Kind,
    pub name: String,
    pub level: i32,
}

/// `inheritance_column = nil`: `type` is just a column.
#[model(table_name = "notes")]
pub struct Note {
    pub id: Id<Note>,
    pub r#type: String,
    pub body: String,
}
