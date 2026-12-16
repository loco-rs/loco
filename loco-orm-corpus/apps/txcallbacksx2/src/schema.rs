//! Migrations and the model for `txcallbacksx2` (D2105): commit and rollback callbacks with `on:` lists,
//! `after_save_commit` / `after_create_commit` ordering, writing to a shared event log.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateNotes;

impl Change for CreateNotes {
    fn change(&self, s: &mut Schema) {
        s.create_table("notes", |t| {
            t.id();
            t.string("title").limit(32);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_txcallbacksx2", CreateNotes),
    )
    .up()
    .await
    .expect("migrate");
}

/// The callbacks' event log (the Ruby side keeps an array).
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn log(event: String) {
    LOG.lock().unwrap().push(event);
}

pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[model(table_name = "notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

impl Callbacks for Note {
    fn callbacks(chain: &mut Chain<Self>) {
        // Declared in this order; commit callbacks run in the order defined (Rails 7.1+ defaults).
        chain
            .after_commit_on(&[Op::Create, Op::Update], |n, _| {
                log(format!("cu {}", n.title))
            })
            .after_commit_on(&[Op::Create, Op::Update], |n, _| {
                log(format!("save_commit {}", n.title))
            })
            .after_commit_on(&[Op::Create], |n, _| {
                log(format!("create_commit {}", n.title))
            })
            .after_commit_on(&[Op::Update], |n, _| {
                log(format!("update_commit {}", n.title))
            })
            .after_commit_on(&[Op::Delete], |n, _| {
                log(format!("destroy_commit {}", n.title))
            })
            .after_rollback_on(&[Op::Create], |n, _| log(format!("rb_create {}", n.title)))
            .after_rollback_on(&[Op::Update], |n, _| log(format!("rb_update {}", n.title)))
            .after_rollback_on(&[Op::Delete], |n, _| log(format!("rb_destroy {}", n.title)))
            .after_rollback(|n, _| log(format!("rb {}", n.title)));
    }
}
