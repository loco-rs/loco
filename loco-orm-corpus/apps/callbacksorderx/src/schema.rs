//! Callbacksorderx (XJ, D2908). Migrations and models. Every callback appends its name to `LOG`; the steps print the log.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn log(event: &str) {
    LOG.lock().unwrap().push(event.to_owned());
}

pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

pub struct CreateCallbacks;

impl Change for CreateCallbacks {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(40);
            t.integer("hits").default(0);
            t.timestamps();
        });
        s.create_table("entries", |t| {
            t.id();
            t.string("msg").limit(60);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_callbacks", CreateCallbacks),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "posts", callbacks)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub hits: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The log table both sides write from `after_save`: rows live and die with the transaction.
#[model(table_name = "entries")]
pub struct Entry {
    pub id: Id<Entry>,
    pub msg: String,
}

macro_rules! ev {
    ($name:expr) => {
        |_| {
            log($name);
            Ok(())
        }
    };
}

impl Callbacks for Post {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_initialize(|_| log("after_initialize"))
            .after_find(|_| log("after_find"))
            .before_validation(|d| {
                log("before_validation");
                // `before_validation { self.title = title.to_s.strip.upcase }`
                let t = d.get(Self::title).unwrap_or_default().trim().to_uppercase();
                d.set(Self::title, t);
                Ok(())
            })
            .validate(|d, e| {
                log("validate");
                let t = d.get(Self::title).unwrap_or_default();
                if t.is_empty() {
                    e.add(Self::title, "can't be blank");
                }
                if t == "BAD" {
                    e.add(Self::title, "is invalid");
                }
            })
            .after_validation(ev!("after_validation"))
            .before_save(ev!("before_save"))
            .before_create(ev!("before_create"))
            .before_update(ev!("before_update"))
            .after_create(ev!("after_create"))
            .after_update(ev!("after_update"))
            .after_save(ev!("after_save"))
            .before_destroy(|_| {
                log("before_destroy");
                Ok(())
            })
            .after_destroy(ev!("after_destroy"))
            .after_commit(|_, _| log("after_commit"))
            .after_rollback(|_, _| log("after_rollback"));
    }
}
