//! Callback order and halting (D1917). Rails keeps `before_save`, `around_save` and `after_save` in one list:
//! a callback runs where it stands in it (`before`s front to back, an `around` nests the rest, `after`s back
//! to front), `prepend: true` puts one first, and every `after_*` is registered with `prepend: true`
//! (`activemodel/lib/active_model/callbacks.rb` `_define_after_model_callback`), so its own `prepend` changes
//! nothing. A `before_validation` that throws `:abort` makes `save!` raise `RecordInvalid`; a halted write
//! raises `RecordNotSaved`, "Failed to save the record" (`persistence.rb:424`). SQLite always, PostgreSQL when
//! `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;

static LOG: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static SERIAL: scratch::Serial = scratch::Serial::new("xc_callback_order_SERIAL");

fn log(name: &'static str) {
    LOG.lock().unwrap().push(name);
}

fn take() -> Vec<&'static str> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[model(table_name = "xc_co_notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

macro_rules! around {
    ($name:literal) => {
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
                if d.get(Self::title).as_deref() == Some("abort") {
                    return Err(Error::aborted::<Self>(Op::Create));
                }
                Ok(())
            })
            .before_save(|_| {
                log("before_save");
                Ok(())
            })
            .around_save(around!("around_save"))
            .before_create(|d| {
                log("before_create");
                if d.get(Self::title).as_deref() == Some("stop") {
                    return Err(Error::aborted::<Self>(Op::Create));
                }
                Ok(())
            })
            .after_save(|_| {
                log("after_save_1");
                Ok(())
            })
            .after_save(|_| {
                log("after_save_2");
                Ok(())
            })
            .before_destroy(|_| {
                log("before_destroy");
                Ok(())
            })
            .around_destroy(around!("around_destroy"))
            .after_destroy(|_| {
                log("after_destroy");
                Ok(())
            })
            // written last, each its own `prepend: true` statement: the later one stands in front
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
                c.before_validation(|_| {
                    log("before_validation_prepended");
                    Ok(())
                });
            })
            .prepend(|c| {
                c.before_destroy(|_| {
                    log("before_destroy_prepended");
                    Ok(())
                })
                .around_destroy(around!("around_destroy_prepended"));
            })
            // `after_save :x, prepend: true`: Rails ignores it, so a plain registration is the same
            .after_save(|_| {
                log("after_save_3");
                Ok(())
            });
    }
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let note = Note::new()
        .set(Note::title, "a")
        .create()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        take(),
        [
            "before_validation_prepended",
            "before_validation",
            // the prepended around stands in front of the prepended before; the two are before the originals
            "around_save_prepended:before",
            "before_save_prepended",
            "before_save",
            "around_save:before",
            "before_create",
            "around_save:after",
            // after_save callbacks run in the order written, between the around halves by list position
            "after_save_1",
            "after_save_2",
            "around_save_prepended:after",
            "after_save_3",
        ]
    );
    note.destroy().on(db).await.unwrap();
    assert_eq!(
        take(),
        [
            // one `prepend` closure keeps the order it was written in
            "before_destroy_prepended",
            "around_destroy_prepended:before",
            "before_destroy",
            "around_destroy:before",
            "around_destroy:after",
            "after_destroy",
            "around_destroy_prepended:after",
        ]
    );

    // a halt in before_validation is `RecordInvalid`, not `RecordNotSaved`
    let halted = Note::new()
        .set(Note::title, "abort")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert!(matches!(halted, Error::Validation(_)), "{halted:?}");
    assert_eq!(halted.to_string(), "Validation failed: ");
    take();

    // a `before_*` that halts after an `around_save` began: that around's after half still runs, innermost
    // first, with no stored row (Rails: the code after `yield` goes on)
    let stopped = Note::new().set(Note::title, "stop").create().on(db).await;
    assert!(stopped.is_err());
    assert_eq!(
        take(),
        [
            "before_validation_prepended",
            "before_validation",
            "around_save_prepended:before",
            "before_save_prepended",
            "before_save",
            "around_save:before",
            "before_create",
            "around_save:after",
            "around_save_prepended:after",
        ]
    );

    // a halted write's message is Rails' `RecordNotSaved`
    let not_saved = Error::aborted::<Note>(Op::Update);
    assert_eq!(not_saved.to_string(), "Failed to save the record");
}

#[tokio::test]
async fn sqlite_callback_order() {
    let _g = SERIAL.lock().await;
    take();
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &["CREATE TABLE xc_co_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)"],
    )
    .await;
}

#[tokio::test]
async fn postgres_callback_order() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let _g = SERIAL.lock().await;
    take();
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xc_co_notes",
            "CREATE TABLE xc_co_notes (id bigserial PRIMARY KEY, title text NOT NULL)",
        ],
    )
    .await;
    raw::execute("DROP TABLE xc_co_notes")
        .run()
        .on(&db)
        .await
        .unwrap();
}
