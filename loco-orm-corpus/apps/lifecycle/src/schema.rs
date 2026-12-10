//! Lifecycle (XF, D1885): items with callbacks and a presence validation, notes destroyed with them.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateLifecycle;

impl Change for CreateLifecycle {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("title").limit(20);
            t.integer("views").default(0);
            t.boolean("flagged").default(false);
            t.integer("score").null();
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("notes", |t| {
            t.id();
            t.big_integer("item_id");
            t.string("body").limit(20);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000013, "create_lifecycle", CreateLifecycle),
    )
    .up()
    .await
    .expect("migrate");
}

/// Callback order, recorded as the callbacks run (the Ruby twin appends to a global array).
pub static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn log(event: &str) {
    HISTORY.lock().expect("history").push(event.to_owned());
}
pub fn take_history() -> Vec<String> {
    std::mem::take(&mut *HISTORY.lock().expect("history"))
}

#[model(callbacks)]
#[has_many(notes: Note, dependent = delete)]
pub struct Item {
    pub id: Id<Item>,
    #[validate(presence)]
    pub title: String,
    #[column(default)]
    pub views: i32,
    #[column(default)]
    pub flagged: bool,
    pub score: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Item {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|_| {
                log("before_validation");
                Ok(())
            })
            .after_validation(|_| {
                log("after_validation");
                Ok(())
            })
            .before_save(|_| {
                log("before_save");
                Ok(())
            })
            .before_create(|_| {
                log("before_create");
                Ok(())
            })
            .after_create(|_| {
                log("after_create");
                Ok(())
            })
            .before_update(|_| {
                log("before_update");
                Ok(())
            })
            .after_update(|_| {
                log("after_update");
                Ok(())
            })
            .after_save(|_| {
                log("after_save");
                Ok(())
            })
            .before_destroy(|_| {
                log("before_destroy");
                Ok(())
            })
            .after_destroy(|_| {
                log("after_destroy");
                Ok(())
            })
            .after_commit(|_, _| log("after_commit"))
            .after_rollback(|_, _| log("after_rollback"));
    }
}

#[model]
pub struct Note {
    pub id: Id<Note>,
    pub item_id: Id<Item>,
    pub body: String,
}
