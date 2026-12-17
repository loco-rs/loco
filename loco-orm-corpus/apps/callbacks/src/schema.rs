//! Migrations and models. Every callback appends its name to `LOG`; the steps print the log.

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

fn halt(stage: &str, title: &str, op: Op) -> Result<()> {
    if title == format!("halt:{stage}") {
        return Err(Error::aborted::<Post>(op));
    }
    Ok(())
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
            .before_validation(|d| {
                log("before_validation");
                halt(
                    "before_validation",
                    &d.get(Self::title).unwrap_or_default(),
                    Op::Create,
                )
            })
            .before_validation_on(Op::Create, ev!("before_validation_on_create"))
            .before_validation_on(Op::Update, ev!("before_validation_on_update"))
            .validate(|_, _| log("validate"))
            .after_validation(ev!("after_validation"))
            .before_save(|d| {
                log("before_save");
                halt(
                    "before_save",
                    &d.get(Self::title).unwrap_or_default(),
                    Op::Create,
                )
            })
            .before_save(|d| {
                // `before_save :cond, if: -> { title == "cond" }`
                if d.get(Self::title).as_deref() == Some("cond") {
                    log("before_save_if");
                }
                // `unless: -> { title == "cond" }`
                if d.get(Self::title).as_deref() != Some("cond") {
                    log("before_save_unless");
                }
                Ok(())
            })
            .around_save(|_| {
                log("around_save:before");
                Ok(Box::new(|_| {
                    log("around_save:after");
                    Ok(())
                }))
            })
            .before_create(|d| {
                log("before_create");
                halt(
                    "before_create",
                    &d.get(Self::title).unwrap_or_default(),
                    Op::Create,
                )
            })
            .around_create(|_| {
                log("around_create:before");
                Ok(Box::new(|_| {
                    log("around_create:after");
                    Ok(())
                }))
            })
            .after_create(ev!("after_create"))
            .before_update(|d| {
                log("before_update");
                halt(
                    "before_update",
                    &d.get(Self::title).unwrap_or_default(),
                    Op::Update,
                )
            })
            .around_update(|_| {
                log("around_update:before");
                Ok(Box::new(|_| {
                    log("around_update:after");
                    Ok(())
                }))
            })
            .after_update(ev!("after_update"))
            .after_save(|row| {
                log("after_save");
                if row.title == "raise" {
                    return Err(Error::Configuration("raise in after_save".into()));
                }
                Ok(())
            })
            .after_touch(ev!("after_touch"))
            .before_destroy(|row| {
                log("before_destroy");
                halt("before_destroy", &row.title, Op::Delete)
            })
            .around_destroy(|_| {
                log("around_destroy:before");
                Ok(Box::new(|_| {
                    log("around_destroy:after");
                    Ok(())
                }))
            })
            .after_destroy(ev!("after_destroy"))
            .before_commit(|_, _| log("before_commit"))
            .after_commit(|_, _| log("after_commit"))
            .after_commit_on(&[Op::Create], |_, _| log("after_commit_on_create"))
            .after_commit_on(&[Op::Update], |_, _| log("after_commit_on_update"))
            .after_commit_on(&[Op::Delete], |_, _| log("after_commit_on_destroy"))
            .after_rollback(|_, _| log("after_rollback"));
    }

    /// `after_save { Entry.create!(msg: "saved #{title}") }`: written on the write's transaction.
    fn after_write_in<E: loco_orm::exec::Primary + loco_orm::query::Lockable>(
        &self,
        op: Op,
        db: &E,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let msg = format!("{:?} {}", op, self.title);
        async move {
            if op != Op::Delete {
                Entry::new().set(Entry::msg, msg).create(db).await?;
            }
            Ok(())
        }
    }
}
