//! Migrations and the models. Every callback appends its name to `LOG`; the steps print the log.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::Yield;

pub static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn log(event: impl Into<String>) {
    LOG.lock().unwrap().push(event.into());
}

pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

pub struct CreateAll;

impl Change for CreateAll {
    fn change(&self, s: &mut Schema) {
        s.create_table("publishers", |t| {
            t.id();
            t.string("name").limit(40);
            t.timestamps();
        });
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(40);
            t.integer("publisher_id").null();
            t.timestamps();
        });
        s.create_table("books", |t| {
            t.id();
            t.integer("author_id");
            t.string("title").limit(40);
            t.datetime("seen_at").null();
            t.timestamps();
        });
        s.create_table("owners", |t| {
            t.id();
            t.string("name").limit(40);
            t.timestamps();
        });
        s.create_table("parcels", |t| {
            t.id();
            t.integer("owner_id");
            t.string("label").limit(40);
            t.timestamps();
        });
        s.create_table("tasks", |t| {
            t.id();
            t.string("title").limit(40);
            t.timestamps();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_all", CreateAll),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(callbacks)]
pub struct Publisher {
    pub id: Id<Publisher>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Publisher {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_touch(|row| {
            log(format!("publisher:after_touch:{}", row.name));
            Ok(())
        });
    }
}

/// `belongs_to :publisher, touch: true`; `has_many :books, dependent: :destroy`, with the `before_destroy` declared
/// before it (the hook runs first, so a halt leaves the books alone).
#[model(callbacks)]
#[belongs_to(publisher: Publisher, optional, touch)]
#[has_many(books: Book, foreign_key = author_id, dependent = delete)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub publisher_id: Option<Id<Publisher>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Author {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .destroy_hooks_before_dependents()
            .before_destroy(|row| {
                log(format!("author:before_destroy:{}", row.name));
                if row.name.starts_with("guard") {
                    return Err(Error::aborted::<Author>(Op::Delete));
                }
                Ok(())
            })
            .after_destroy(|row| {
                log(format!("author:after_destroy:{}", row.name));
                Ok(())
            })
            .after_touch(|row| {
                log(format!("author:after_touch:{}", row.name));
                Ok(())
            });
    }
}

#[model(callbacks)]
#[belongs_to(author: Author, touch)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub seen_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Book {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_touch(|row| {
                log(format!("book:after_touch:{}", row.title));
                Ok(())
            })
            .before_destroy(|row| {
                log(format!("book:before_destroy:{}", row.title));
                Ok(())
            })
            .after_destroy(|row| {
                log(format!("book:after_destroy:{}", row.title));
                Ok(())
            });
    }
}

/// `has_many :parcels, dependent: :destroy` first, then the `before_destroy` (the books go before the halt).
#[model(callbacks)]
#[has_many(parcels: Parcel, foreign_key = owner_id, dependent = delete)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Owner {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy(|row| {
            log(format!("owner:before_destroy:{}", row.name));
            if row.name.starts_with("guard") {
                return Err(Error::aborted::<Owner>(Op::Delete));
            }
            Ok(())
        });
    }
}

#[model(callbacks)]
#[belongs_to(owner: Owner)]
pub struct Parcel {
    pub id: Id<Parcel>,
    pub owner_id: Id<Owner>,
    pub label: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Parcel {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_destroy(|row| {
                log(format!("parcel:before_destroy:{}", row.label));
                Ok(())
            })
            .after_destroy(|row| {
                log(format!("parcel:after_destroy:{}", row.label));
                Ok(())
            });
    }
}

#[model(table_name = "tasks", callbacks)]
pub struct Task {
    pub id: Id<Task>,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// `throw(:abort)` (an around callback that does not `yield`) when the title is `halt:<stage>`.
fn halts(stage: &str, title: &str) -> bool {
    title == format!("halt:{stage}")
}

fn title_of(d: &Draft<'_, Task>) -> String {
    d.get(Task::title).unwrap_or_default()
}

/// An around callback that `yield`s unless the title says to halt at this stage: the after half runs either way.
macro_rules! around_write {
    ($name:expr) => {
        |d| {
            log(concat!($name, ":before"));
            let finish: loco_orm::Finish<Task> = Box::new(|_| {
                log(concat!($name, ":after"));
                Ok(())
            });
            Ok(if halts($name, &title_of(d)) {
                Yield::Skip(finish)
            } else {
                Yield::Run(finish)
            })
        }
    };
}

impl Callbacks for Task {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_save(|_| {
                log("before_save_1");
                Ok(())
            })
            .around_save_or_skip(around_write!("around_save_1"))
            .around_save_or_skip(around_write!("around_save_2"))
            .before_save(|_| {
                log("before_save_2");
                Ok(())
            })
            .around_create_or_skip(around_write!("around_create"))
            .around_update_or_skip(around_write!("around_update"))
            .after_save(|_| {
                log("after_save");
                Ok(())
            })
            .around_destroy_or_skip(|row| {
                log("around_destroy:before");
                let finish: loco_orm::Finish<Task> = Box::new(|_| {
                    log("around_destroy:after");
                    Ok(())
                });
                Ok(if halts("around_destroy", &row.title) {
                    Yield::Skip(finish)
                } else {
                    Yield::Run(finish)
                })
            })
            .before_destroy(|_| {
                log("before_destroy");
                Ok(())
            })
            .after_destroy(|_| {
                log("after_destroy");
                Ok(())
            });
    }
}
