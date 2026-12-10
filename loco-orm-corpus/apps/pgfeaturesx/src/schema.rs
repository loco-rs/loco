//! Raw DDL (the features under test), one set per dialect, and the models over it.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::pg::{Citext, Ltree};
use loco_orm::prelude::*;

pub struct CreatePgfeaturesx;

impl Change for CreatePgfeaturesx {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("email").limit(40);
            t.boolean("deleted").default(false);
        });
        s.add_index("accounts", "email")
            .unique()
            .name("uniq_active_email")
            .where_("deleted = false");
        s.create_table("people", |t| {
            t.id();
            t.string("email").limit(40);
        });
        s.add_index("people", "email")
            .unique()
            .name("uniq_lower_email")
            .expression("lower(email)");
        s.on(Dialect::Postgres, |s| {
            s.enable_extension("citext");
            s.enable_extension("ltree");
            s.create_table("parents", |t| {
                t.id();
                t.string("name").limit(16);
            });
            s.create_table("children", |t| {
                t.id();
                t.big_integer("parent_id");
                t.foreign_key("parent_id", "parents", "id").deferrable();
            });
            s.create_table("labels", |t| {
                t.id();
                t.citext("name");
            });
            s.add_index("labels", "name").unique();
            s.create_table("nodes", |t| {
                t.id();
                t.ltree("path");
            });
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_pgfeaturesx", CreatePgfeaturesx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Account {
    pub id: Id<Account>,
    pub email: String,
    #[column(default)]
    pub deleted: bool,
}

#[model]
pub struct Person {
    pub id: Id<Person>,
    pub email: String,
}

#[model]
pub struct Parent {
    pub id: Id<Parent>,
    pub name: String,
}

#[model]
pub struct Child {
    pub id: Id<Child>,
    pub parent_id: i64,
}

#[model]
pub struct Label {
    pub id: Id<Label>,
    pub name: Citext,
}

#[model]
pub struct Node {
    pub id: Id<Node>,
    pub path: Ltree,
}
