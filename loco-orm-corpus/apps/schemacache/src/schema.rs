//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateBase;

impl Change for CreateBase {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("name").limit(20);
            t.integer("qty").default(0);
        });
        s.create_table("legacies", |t| {
            t.id();
            t.string("name").limit(20);
            t.string("secret").limit(20).null();
        });
    }
}

pub struct CreateExtras;

impl Change for CreateExtras {
    fn change(&self, s: &mut Schema) {
        s.create_table("extras", |t| {
            t.id();
            t.string("label").limit(20);
            t.integer("weight").null();
        });
    }
}

/// Migration 1 only: the first `migrate`.
pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_base", CreateBase),
    )
    .up()
    .await
    .expect("migrate");
}

/// Both migrations: `db:migrate` again, which runs migration 2 and clears the schema cache.
pub async fn migrate_extras(db: &Db) {
    Migrator::new(
        db,
        Migrations::new()
            .add(20260301000001, "create_base", CreateBase)
            .add(20260301000002, "create_extras", CreateExtras),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    #[column(default)]
    pub qty: i32,
}

#[model(table_name = "legacies", ignored_columns = ["secret"])]
pub struct Legacy {
    pub id: Id<Legacy>,
    pub name: String,
}
