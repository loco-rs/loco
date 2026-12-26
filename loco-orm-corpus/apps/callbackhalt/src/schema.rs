//! Migrations and the model. Every callback appends its name to `LOG`; the steps print the log.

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

pub struct CreateNotes;

impl Change for CreateNotes {
    fn change(&self, s: &mut Schema) {
        s.create_table("notes", |t| {
            t.id();
            t.string("title").limit(40);
            t.integer("hits").default(0);
            t.timestamps();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_notes", CreateNotes),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
    pub hits: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// `throw(:abort)` when the title is `halt:<stage>`.
fn halt(stage: &str, title: &str, op: Op) -> Result<()> {
    if title == format!("halt:{stage}") {
        return Err(Error::aborted::<Note>(op));
    }
    Ok(())
}

fn title_of(d: &Draft<'_, Note>) -> String {
    d.get(Note::title).unwrap_or_default()
}

macro_rules! ev {
    ($name:expr) => {
        |_| {
            log($name);
            Ok(())
        }
    };
}

macro_rules! around {
    ($name:expr) => {
        |_| {
            log(concat!($name, ":before"));
            Ok(Box::new(|_| {
                log(concat!($name, ":after"));
                Ok(())
            }))
        }
    };
}

impl Callbacks for Note {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|d| {
                log("before_validation");
                halt("before_validation", &title_of(d), Op::Create)
            })
            .validate(|_, _| log("validate"))
            .after_validation(ev!("after_validation"))
            .before_save(|d| {
                log("before_save_1");
                halt("before_save_1", &title_of(d), Op::Create)
            })
            .before_save(|d| {
                log("before_save_2");
                halt("before_save_2", &title_of(d), Op::Create)
            })
            .before_save(|_d| {
                log("before_save_3");
                Ok(())
            })
            .around_save(around!("around_save_1"))
            .around_save(around!("around_save_2"))
            .before_create(|d| {
                log("before_create");
                halt("before_create", &title_of(d), Op::Create)
            })
            .after_create(ev!("after_create"))
            .before_update(|d| {
                log("before_update");
                halt("before_update", &title_of(d), Op::Update)
            })
            .after_update(ev!("after_update"))
            .after_save(|row| {
                log("after_save_1");
                if row.title == "raise" {
                    return Err(Error::Configuration("raise in after_save".into()));
                }
                Ok(())
            })
            .after_save(ev!("after_save_2"))
            .before_destroy(|row| {
                log("before_destroy_1");
                halt("before_destroy_1", &row.title, Op::Delete)
            })
            .before_destroy(|row| {
                log("before_destroy_2");
                halt("before_destroy_2", &row.title, Op::Delete)
            })
            .around_destroy(around!("around_destroy"))
            .after_destroy(ev!("after_destroy"))
            .after_commit(|_, _| log("after_commit"))
            .after_rollback(|_, _| log("after_rollback"))
            // `before_save :p, prepend: true` and friends, written last, run first; one statement each,
            // so a later one stands in front of an earlier one
            .prepend(|c| {
                c.before_validation(|_| {
                    log("before_validation_prepended");
                    Ok(())
                });
            })
            .prepend(|c| {
                c.before_save(|_| {
                    log("before_save_prepended");
                    Ok(())
                });
            })
            .prepend(|c| {
                c.around_save(around!("around_save_prepended"));
            })
            .prepend(|c| {
                c.before_destroy(|_| {
                    log("before_destroy_prepended");
                    Ok(())
                });
            })
            // `after_save :a, prepend: true`: Rails ignores it, the order stays the definition order
            .after_save(ev!("after_save_prepend_ignored"));
    }
}
