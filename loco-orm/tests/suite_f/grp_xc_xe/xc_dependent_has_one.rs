//! A `has_one` with `dependent: :delete` / `:nullify` loads its row and writes only when there is one (Rails
//! `HasOneAssociation#delete`); a `has_many` `delete_all` / `nullify` sends its statement whatever is there (D2210).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;

static WRITES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SERIAL: scratch::Serial = scratch::Serial::new("xc_dependent_has_one_SERIAL");

#[model(table_name = "xc_dho_people")]
#[has_one(badge: Badge, foreign_key = person_id, dependent = nullify)]
#[has_one(avatar: Avatar, foreign_key = person_id, dependent = delete_all)]
#[has_many(notes: Note, foreign_key = person_id, dependent = delete_all)]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
}

macro_rules! child {
    ($($m:ident => $t:literal),+) => {$(
        #[model(table_name = $t)]
        pub struct $m {
            pub id: Id<$m>,
            pub name: String,
            pub person_id: Option<Id<Person>>,
        }
    )+};
}
child!(Badge => "xc_dho_badges", Avatar => "xc_dho_avatars", Note => "xc_dho_notes");

async fn setup() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for t in ["badges", "avatars", "notes"] {
        raw::execute(&format!("CREATE TABLE xc_dho_{t} (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, person_id INTEGER)"))
            .run().on(&db)
            .await
            .unwrap();
    }
    raw::execute(
        "CREATE TABLE xc_dho_people (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    db.on_statement(|e| {
        let sql = e.sql();
        if sql.starts_with("DELETE") || sql.starts_with("UPDATE") {
            WRITES
                .lock()
                .unwrap()
                .push(sql.split('"').nth(1).unwrap_or("").to_owned());
        }
    });
    db
}

fn take() -> Vec<String> {
    std::mem::take(&mut *WRITES.lock().unwrap())
}

#[tokio::test]
async fn a_has_one_without_a_row_writes_nothing() {
    let _g = SERIAL.lock().await;
    let db = setup().await;
    let p = Person::new()
        .set(Person::name, "a")
        .create()
        .on(&db)
        .await
        .unwrap();
    take();
    p.destroy().on(&db).await.unwrap();
    assert_eq!(take(), ["xc_dho_notes", "xc_dho_people"]);
}

#[tokio::test]
async fn a_has_one_with_a_row_is_acted_on() {
    let _g = SERIAL.lock().await;
    let db = setup().await;
    let p = Person::new()
        .set(Person::name, "b")
        .create()
        .on(&db)
        .await
        .unwrap();
    Badge::new()
        .set(Badge::name, "x")
        .set(Badge::person_id, p.id)
        .create()
        .on(&db)
        .await
        .unwrap();
    Avatar::new()
        .set(Avatar::name, "y")
        .set(Avatar::person_id, p.id)
        .create()
        .on(&db)
        .await
        .unwrap();
    take();
    p.destroy().on(&db).await.unwrap();
    assert_eq!(
        take(),
        [
            "xc_dho_badges",
            "xc_dho_avatars",
            "xc_dho_notes",
            "xc_dho_people"
        ]
    );
    assert_eq!(Badge::query().count().on(&db).await.unwrap(), 1);
    assert_eq!(Avatar::query().count().on(&db).await.unwrap(), 0);
}
