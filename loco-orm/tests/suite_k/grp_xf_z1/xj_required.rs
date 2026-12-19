//! D1928: `belongs_to(parent: P, required)` with no `foreign_key` checks `<parent>_id`, the key
//! Rails derives. A save that leaves the key NULL (or omits it) is "Parent must exist".

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xjr_owners")]
pub struct Owner {
    pub id: Id<Owner>,
}

#[model(table_name = "xjr_badges")]
#[belongs_to(owner: Owner, required)]
pub struct Badge {
    pub id: Id<Badge>,
    pub owner_id: Option<Id<Owner>>,
    pub label: String,
}

#[tokio::test]
async fn a_required_belongs_to_checks_the_derived_key() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE xjr_owners (id INTEGER PRIMARY KEY AUTOINCREMENT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE xjr_badges (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER, label TEXT NOT NULL)")
        .run().on(&db)
        .await
        .unwrap();
    let owner = Owner::new().create().on(&db).await.unwrap();
    // The key left out is NULL: no parent.
    let error = Badge::new()
        .set(Badge::label, "a")
        .create()
        .on(&db)
        .await
        .unwrap_err();
    let Error::Validation(errors) = &error else {
        panic!("{error}")
    };
    assert_eq!(errors.full_messages(), ["Owner must exist"]);
    // A key that names no row.
    let error = Badge::new()
        .set(Badge::label, "b")
        .set(Badge::owner_id, Some(Id::new(99)))
        .create()
        .on(&db)
        .await
        .unwrap_err();
    let Error::Validation(errors) = &error else {
        panic!("{error}")
    };
    assert_eq!(errors.full_messages(), ["Owner must exist"]);
    // A parent that exists.
    Badge::new()
        .set(Badge::label, "c")
        .set(Badge::owner_id, Some(owner.id))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(Badge::query().count().on(&db).await.unwrap(), 1);
}
