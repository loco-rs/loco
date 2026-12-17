//! Migrations and the model for the `txcallbacks` corpus app: save, commit and rollback callbacks
//! that write to a shared event log, so the steps print the order they ran in.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTxcallbacks;

impl Change for CreateTxcallbacks {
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
        Migrations::new().add(20260301000001, "create_txcallbacks", CreateTxcallbacks),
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
        chain
            .after_save(|n| {
                log(format!("save {}", n.title));
                Ok(())
            })
            .after_commit_on(&[Op::Create], |n, _| {
                log(format!("commit create {}", n.title))
            })
            .after_commit_on(&[Op::Update], |n, _| {
                log(format!("commit update {}", n.title))
            })
            .after_commit_on(&[Op::Delete], |n, _| {
                log(format!("commit destroy {}", n.title))
            })
            .try_after_commit(|n, _| {
                if n.title == "boom" {
                    log("raise boom".into());
                    return Err(Error::Configuration("boom".into()));
                }
                Ok(())
            })
            .after_rollback(|n, _| log(format!("rollback {}", n.title)));
    }
}
