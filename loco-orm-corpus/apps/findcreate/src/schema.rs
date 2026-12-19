//! Findcreate (D1893): migrations and models for the find-or-create family, the existence predicates and `sole`.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateFindcreate;

impl Change for CreateFindcreate {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("email").limit(40);
            t.string("name").limit(20);
            t.string("role").limit(10);
            t.integer("age").null();
            t.integer("logins").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("email");
        });
        s.create_table("tags", |t| {
            t.id();
            t.string("name").limit(20);
            t.string("kind").limit(10).null();
            t.unique("name");
        });
        s.create_table("notes", |t| {
            t.id();
            t.string("body").limit(20);
            t.string("kind").limit(10);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000005, "create_findcreate", CreateFindcreate),
    )
    .up()
    .await
    .expect("migrate");
}

/// The column's default (Rails reads it from the schema: `User.new.logins` is 0).
fn zero() -> i32 {
    0
}

#[model]
pub struct User {
    pub id: Id<User>,
    pub email: String,
    pub name: String,
    pub role: String,
    pub age: Option<i32>,
    #[column(default, initial = zero)]
    pub logins: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Tag {
    pub id: Id<Tag>,
    #[validate(presence, uniqueness)]
    pub name: String,
    pub kind: Option<String>,
}

#[model]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
    pub kind: String,
}
