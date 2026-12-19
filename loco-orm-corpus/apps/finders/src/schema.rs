//! Migrations and the model for the `finders` corpus app: find, find_by, sole, first/last(n).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateFinders;

impl Change for CreateFinders {
    fn change(&self, s: &mut Schema) {
        s.create_table("books", |t| {
            t.id();
            t.string("title").limit(32);
            t.integer("pages");
        });
        s.create_table("shelves", |t| {
            t.id();
            t.string("name").limit(32);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_finders", CreateFinders),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
    pub pages: i32,
}

/// A table with no rows: the finders' errors on an empty relation.
#[model]
pub struct Shelf {
    pub id: Id<Shelf>,
    pub name: String,
}
