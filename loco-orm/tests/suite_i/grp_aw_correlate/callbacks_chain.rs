//! Callback chains: several callbacks per point, in Rails' order, on both
//! dialects. `docs/guide/querying.md` §62 is `guide_example`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use super::scratch;
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

static SERIAL: scratch::Serial = scratch::Serial::new("callbacks_chain_SERIAL");
static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(event: &str) {
    HISTORY.lock().unwrap().push(event.to_owned());
}

fn history() -> Vec<String> {
    std::mem::take(&mut *HISTORY.lock().unwrap())
}

/// A note with a callback at every point.
#[model(table_name = "a3f_notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: Option<String>,
}

impl Callbacks for Note {
    fn callbacks(chain: &mut Chain<Self>) {
        // ActiveRecord's own order for commit callbacks, as this test was written.
        chain
            .commit_in_reverse_order()
            .after_initialize(|row| {
                log(if row.is_some() {
                    "after_initialize(found)"
                } else {
                    "after_initialize(new)"
                });
            })
            .after_find(|_| log("after_find"))
            .before_validation(|_| {
                log("before_validation");
                Ok(())
            })
            .before_validation_on(Op::Create, |_| {
                log("before_validation_on_create");
                Ok(())
            })
            .before_validation_on(Op::Update, |_| {
                log("before_validation_on_update");
                Ok(())
            })
            .validate(|_, _| log("validate"))
            .after_validation(|_| {
                log("after_validation");
                Ok(())
            })
            .before_save(|draft| {
                if draft.get(Self::title).as_deref() == Some("halt") {
                    return Err(Error::aborted::<Self>(Op::Create));
                }
                log("before_save");
                Ok(())
            })
            .around_save(|_| {
                log("around_save:before");
                Ok(Box::new(|_| {
                    log("around_save:after");
                    Ok(())
                }))
            })
            .before_create(|_| {
                log("before_create");
                Ok(())
            })
            .around_create(|_| {
                log("around_create:before");
                Ok(Box::new(|_| {
                    log("around_create:after");
                    Ok(())
                }))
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
            .around_destroy(|_| {
                log("around_destroy:before");
                Ok(Box::new(|_| {
                    log("around_destroy:after");
                    Ok(())
                }))
            })
            .after_destroy(|_| {
                log("after_destroy");
                Ok(())
            })
            .after_commit(|_, _| log("after_commit:first"))
            .after_commit(|_, _| log("after_commit:second"))
            .after_commit_on(&[Op::Delete], |_, _| log("after_commit_on_destroy"))
            .before_commit(|_, _| log("before_commit"))
            .after_commit_prepend(|_, _| log("after_commit:prepended"))
            .after_rollback(|_, _| log("after_rollback"));
    }
}

/// The same table, commit callbacks in definition order.
#[model(table_name = "a3f_notes", callbacks)]
pub struct Ordered {
    pub id: Id<Ordered>,
    pub title: Option<String>,
}

impl Callbacks for Ordered {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .commit_in_definition_order()
            .after_commit(|_, _| log("first"))
            .after_commit(|_, _| log("second"));
    }
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE a3f_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS a3f_notes",
    "CREATE TABLE a3f_notes (id bigserial PRIMARY KEY, title text)",
];

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn on(db: &Db) -> Self {
        let seen = Self::default();
        let sink = seen.0.clone();
        db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
        seen
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
            .into_iter()
            .filter(|s| {
                !s.starts_with("BEGIN") && !s.starts_with("COMMIT") && !s.starts_with("ROLLBACK")
            })
            .map(|s| s.split(" RETURNING ").next().unwrap().to_owned())
            .collect()
    }
}

/// `Note.create(title: ..)`: every callback of a create, then the commit ones, last first.
async fn guide_example(db: &Db) -> Result<Note> {
    Note::new().set(Note::title, "hello").create().on(db).await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);
    history();

    // Create: validation, save, create, around halves nested, commit callbacks in reverse.
    let note = guide_example(db).await?;
    assert_eq!(
        history(),
        [
            "after_initialize(new)",
            "before_validation",
            "before_validation_on_create",
            "validate",
            "after_validation",
            "before_save",
            "around_save:before",
            "before_create",
            "around_create:before",
            "around_create:after",
            "after_create",
            "around_save:after",
            "after_save",
            "before_commit",
            "after_commit:second",
            "after_commit:first",
            "after_commit:prepended",
        ]
    );
    assert_eq!(seen.take().len(), 1);

    // Update runs the update chain; a change that differs sends one UPDATE.
    let found = Note::find(note.id).on(db).await?;
    assert_eq!(history(), ["after_find", "after_initialize(found)"]);
    found
        .change()
        .set(Note::title, "renamed")
        .update()
        .on(db)
        .await?;
    assert_eq!(
        history(),
        [
            "before_validation",
            "before_validation_on_update",
            "validate",
            "after_validation",
            "before_save",
            "around_save:before",
            "before_update",
            "after_update",
            "around_save:after",
            "after_save",
            "before_commit",
            "after_commit:second",
            "after_commit:first",
            "after_commit:prepended",
        ]
    );
    seen.take();

    // Destroy.
    Note::find(note.id).on(db).await?.destroy().on(db).await?;
    history();
    assert_eq!(Note::query().count().on(db).await?, 0);
    let again = Note::new()
        .set(Note::title, "again")
        .create()
        .on(db)
        .await?;
    history();
    again.destroy().on(db).await?;
    assert_eq!(
        history(),
        [
            "before_destroy",
            "around_destroy:before",
            "around_destroy:after",
            "after_destroy",
            "before_commit",
            "after_commit_on_destroy",
            "after_commit:second",
            "after_commit:first",
            "after_commit:prepended",
        ]
    );

    // Halting: `before_save` returning `Error::aborted` sends no statement and runs nothing after.
    seen.take();
    let halted = Note::new().set(Note::title, "halt").create().on(db).await;
    assert!(matches!(halted, Err(Error::Aborted { .. })));
    assert!(seen.take().is_empty());
    assert!(!history()
        .iter()
        .any(|e| e.starts_with("after_c") || e.starts_with("after_s")));
    assert_eq!(Note::query().count().on(db).await?, 0);

    // `valid?` is one thing: the sync check runs the validation callbacks too.
    history();
    Note::new().set(Note::title, "valid").validate().unwrap();
    assert_eq!(
        history(),
        [
            "after_initialize(new)",
            "before_validation",
            "before_validation_on_create",
            "validate",
            "after_validation",
        ]
    );

    // `run_after_transaction_callbacks_in_order_defined`.
    Ordered::new()
        .set(Ordered::title, "x")
        .create()
        .on(db)
        .await?;
    assert_eq!(history(), ["first", "second"]);
    Ok(())
}

/// A long read builds its records while rows arrive, but a callback waits for the end of the
/// statement: it may run statements of its own.
async fn callbacks_wait_for_the_statement(db: &Db) -> Result<()> {
    raw::execute(
        "INSERT INTO a3f_notes (title) WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL \
         SELECT n + 1 FROM t WHERE n < 300) SELECT 'long' FROM t",
    )
    .run()
    .on(db)
    .await?;
    let tx = db.begin().await?;
    history();
    db.on_statement(|event| {
        if event.sql().contains("a3f_notes") {
            log("statement");
        }
    });
    let text = "SELECT * FROM a3f_notes WHERE title = 'long'";
    let typed = Note::filter(Note::title.eq("long")).all().on(&tx).await?;
    let typed = (typed.len(), history());
    let raw = raw::query::<Note>(text).all().on(&tx).await?;
    let raw = (raw.len(), history());
    tx.rollback().await?;
    assert_eq!((typed.0, raw.0), (300, 300));
    assert_eq!(raw.1[0], "statement");
    assert_eq!(raw.1.len(), 601);
    assert_eq!(typed.1[0], "statement");
    assert_eq!(typed.1.len(), 601);
    Ok(())
}

#[tokio::test]
async fn both_dialects() -> Result<()> {
    let _serial = SERIAL.lock().await;
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await?;
    callbacks_wait_for_the_statement(&db).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("a3_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    callbacks_wait_for_the_statement(&db).await?;
    raw::execute("DROP TABLE a3f_notes").run().on(&db).await?;
    Ok(())
}

#[tokio::test]
async fn sql_snapshot() -> Result<()> {
    let _serial = SERIAL.lock().await;
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    let seen = Seen::on(&db);
    guide_example(&db).await?;
    assert_eq!(
        seen.take(),
        [r#"INSERT INTO "a3f_notes" ("title") VALUES (?)"#]
    );
    Ok(())
}
