//! D1940: a `belongs_to` `dependent: :destroy` destroys its target as itself (Rails sets
//! `destroyed_by_association` for `has_one` / `has_many` only), and a `restrict` refusal reads as
//! Rails' `DeleteRestrictionError` ("Cannot delete record because of dependent <name>").
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use std::sync::Mutex;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[model(table_name = "d1940_owners", callbacks)]
#[has_many(locks: Lock, foreign_key = owner_id, dependent = restrict)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}
impl Callbacks for Owner {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|row, by| {
            LOG.lock().unwrap().push(format!("owner:{}:{by}", row.name));
            Ok(())
        });
    }
}

#[model(table_name = "d1940_locks")]
#[belongs_to(owner: Owner)]
pub struct Lock {
    pub id: Id<Lock>,
    pub owner_id: Id<Owner>,
}

#[model(table_name = "d1940_badges")]
#[belongs_to(holder: Owner, foreign_key = holder_id, dependent = delete)]
pub struct Badge {
    pub id: Id<Badge>,
    pub holder_id: Id<Owner>,
}

#[tokio::test]
async fn belongs_to_dependent_is_not_by_association_and_restrict_has_rails_text() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for ddl in [
        "CREATE TABLE d1940_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
        "CREATE TABLE d1940_locks (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL)",
        "CREATE TABLE d1940_badges (id INTEGER PRIMARY KEY AUTOINCREMENT, holder_id INTEGER NOT NULL)",
    ] {
        raw::execute(ddl).run().on(&db).await.unwrap();
    }
    let ann = Owner::new()
        .set(Owner::name, "ann")
        .create()
        .on(&db)
        .await
        .unwrap();
    let badge = Badge::new()
        .set(Badge::holder_id, ann.id)
        .create()
        .on(&db)
        .await
        .unwrap();
    badge.destroy().on(&db).await.unwrap();
    assert_eq!(*LOG.lock().unwrap(), ["owner:ann:false"]);

    let bob = Owner::new()
        .set(Owner::name, "bob")
        .create()
        .on(&db)
        .await
        .unwrap();
    Lock::new()
        .set(Lock::owner_id, bob.id)
        .create()
        .on(&db)
        .await
        .unwrap();
    let Err(Error::ForeignKeyViolation(v)) = bob.destroy().on(&db).await else {
        panic!("a restrict refuses");
    };
    assert_eq!(v.message, "Cannot delete record because of dependent locks");
}
