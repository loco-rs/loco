//! What `callbacksx3` found (D2207). An `around_*_or_skip` that does not yield (`Yield::Skip`) leaves the rest of the chain
//! and the statement out, runs its own after half (and the outer ones) with no row, and ends the write as a halt does. A
//! `belongs_to .. touch` runs after the model's own `after_create|update|destroy|touch` callbacks (Rails declares it
//! first, and its `touch_later` is sent at the commit), and not for a parent the delete in progress is destroying.
//! SQLite.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Yield;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SERIAL: scratch::Serial = scratch::Serial::new("xc_callbacks_x3_SERIAL");

fn log(s: impl Into<String>) {
    LOG.lock().unwrap().push(s.into());
}

fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[model(table_name = "xc_x3_tasks", callbacks)]
pub struct Task {
    pub id: Id<Task>,
    pub title: String,
}

impl Callbacks for Task {
    fn callbacks(chain: &mut Chain<Self>) {
        let after = |name: &'static str| -> loco_orm::Finish<Self> {
            Box::new(move |row| {
                log(format!("{name}:after:{}", row.is_some()));
                Ok(())
            })
        };
        chain
            .around_save_or_skip(move |d| {
                log("save:before");
                let finish = after("save");
                Ok(if d.get(Self::title).unwrap_or_default() == "skip" {
                    Yield::Skip(finish)
                } else {
                    Yield::Run(finish)
                })
            })
            .before_save(|_| {
                log("before_save");
                Ok(())
            })
            .around_destroy_or_skip(move |row| {
                log("destroy:before");
                let finish = after("destroy");
                Ok(if row.title == "skip" {
                    Yield::Skip(finish)
                } else {
                    Yield::Run(finish)
                })
            })
            .after_destroy(|_| {
                log("after_destroy");
                Ok(())
            });
    }
}

#[model(table_name = "xc_x3_owners", callbacks)]
#[has_many(pets: Pet, foreign_key = owner_id, dependent = delete)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
    pub updated_at: Timestamp,
}

impl Callbacks for Owner {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_touch(|row| {
            log(format!("owner:after_touch:{}", row.name));
            Ok(())
        });
    }
}

#[model(table_name = "xc_x3_pets", callbacks)]
#[belongs_to(owner: Owner, touch)]
pub struct Pet {
    pub id: Id<Pet>,
    pub owner_id: Id<Owner>,
    pub name: String,
    pub updated_at: Timestamp,
}

impl Callbacks for Pet {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_create(|_| {
                log("pet:after_create");
                Ok(())
            })
            .after_update(|_| {
                log("pet:after_update");
                Ok(())
            })
            .after_destroy(|_| {
                log("pet:after_destroy");
                Ok(())
            })
            .after_touch(|_| {
                log("pet:after_touch");
                Ok(())
            });
    }
}

async fn setup() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for ddl in [
        "CREATE TABLE xc_x3_tasks (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
        "CREATE TABLE xc_x3_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, updated_at TEXT NOT NULL)",
        "CREATE TABLE xc_x3_pets (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL, name TEXT NOT NULL, updated_at TEXT NOT NULL)",
    ] {
        raw::execute(ddl).run().on(&db).await.unwrap();
    }
    db
}

#[tokio::test]
async fn skip_runs_the_after_half_and_ends_as_a_halt() {
    let _g = SERIAL.lock().await;
    let db = setup().await;
    let err = Task::new()
        .set(Task::title, "skip")
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Aborted { .. }), "{err}");
    assert_eq!(take(), ["save:before", "save:after:false"]);
    assert_eq!(Task::query().count().on(&db).await.unwrap(), 0);

    let task = Task::new()
        .set(Task::title, "ok")
        .create()
        .on(&db)
        .await
        .unwrap();
    take();
    let err = task
        .change()
        .set(Task::title, "skip")
        .update()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Aborted { .. }), "{err}");
    // An update has the stored row to hand the after half (Rails: the record in memory).
    assert_eq!(take(), ["save:before", "save:after:true"]);

    let task = Task::new().set(Task::title, "skip").create().on(&db).await;
    assert!(task.is_err());
    take();
    raw::execute("INSERT INTO xc_x3_tasks (title) VALUES ('skip')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let stored = Task::query()
        .filter(Task::title.eq("skip"))
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    let err = stored.destroy().on(&db).await.unwrap_err();
    assert!(matches!(err, Error::NotDestroyed { .. }), "{err}");
    assert_eq!(
        take(),
        ["destroy:before", "destroy:after:true", "after_destroy"]
    );
    assert_eq!(
        Task::query()
            .filter(Task::title.eq("skip"))
            .count()
            .on(&db)
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn a_yielding_around_runs_both_halves() {
    let _g = SERIAL.lock().await;
    let db = setup().await;
    let task = Task::new()
        .set(Task::title, "ok")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(take(), ["save:before", "before_save", "save:after:true"]);
    task.destroy().on(&db).await.unwrap();
    assert_eq!(
        take(),
        ["destroy:before", "destroy:after:true", "after_destroy"]
    );
}

#[tokio::test]
async fn parent_touches_follow_the_models_own_callbacks() {
    let _g = SERIAL.lock().await;
    let db = setup().await;
    let owner = Owner::new()
        .set(Owner::name, "o")
        .create()
        .on(&db)
        .await
        .unwrap();
    take();
    let pet = Pet::new()
        .set(Pet::owner_id, owner.id)
        .set(Pet::name, "rex")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(take(), ["pet:after_create", "owner:after_touch:o"]);
    let pet = pet
        .change()
        .set(Pet::name, "max")
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(take(), ["pet:after_update", "owner:after_touch:o"]);
    pet.touch().on(&db).await.unwrap();
    assert_eq!(take(), ["pet:after_touch", "owner:after_touch:o"]);
    pet.destroy().on(&db).await.unwrap();
    assert_eq!(take(), ["pet:after_destroy", "owner:after_touch:o"]);
}

#[tokio::test]
async fn an_owner_being_destroyed_is_not_touched_by_its_pets() {
    let _g = SERIAL.lock().await;
    let db = setup().await;
    let owner = Owner::new()
        .set(Owner::name, "o")
        .create()
        .on(&db)
        .await
        .unwrap();
    for name in ["a", "b"] {
        Pet::new()
            .set(Pet::owner_id, owner.id)
            .set(Pet::name, name)
            .create()
            .on(&db)
            .await
            .unwrap();
    }
    take();
    owner.destroy().on(&db).await.unwrap();
    assert_eq!(take(), ["pet:after_destroy", "pet:after_destroy"]);
}
