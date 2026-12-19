//! Saved changes in after callbacks and inherited / skipped callbacks (D1925). `SavedChanges` is Rails'
//! `saved_change_to_<attr>?`, `saved_change_to_<attr>`, `attribute_before_last_save` and `saved_changes.keys`;
//! `Chain::inherit::<Base>()` takes a base model's callbacks into a single-table-inheritance subtype and
//! `skip_callback` switches one off by name. SQLite always, Postgres when `ORM_PG_URL` is set (one test:
//! the callbacks log into one list).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Point;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(s: &str) {
    LOG.lock().unwrap().push(s.to_owned());
}
fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[db_enum(text)]
pub enum Kind {
    #[stored("Special")]
    Special,
}

#[model(table_name = "xi_ci_things", sti(column = kind), callbacks)]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
    pub qty: i32,
    pub note: Option<String>,
    pub kind: Option<Kind>,
}

impl Callbacks for Thing {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_save(|_| {
                log("thing.bs:first");
                Ok(())
            })
            .name(Point::BeforeSave, "first")
            .before_save(|d| {
                log(&format!("thing.bs:name={:?}", d.current(Thing::name)));
                Ok(())
            })
            .name(Point::BeforeSave, "second")
            .before_destroy(|row| {
                log(&format!("thing.bd:{}", row.name));
                Ok(())
            })
            .after_save_changes(|_, saved| {
                log(&format!(
                    "thing.as:created={} qty={:?} before={:?} cols={:?}",
                    saved.created(),
                    saved.change(Thing::qty),
                    saved.before(Thing::qty),
                    saved.columns()
                ));
                Ok(())
            })
            .name(Point::AfterSave, "report")
            .after_find(|row| log(&format!("thing.find:{}", row.name)));
    }
}

#[model(table_name = "xi_ci_things", sti(column = kind, kinds = [Kind::Special]), callbacks)]
pub struct Special {
    pub id: Id<Special>,
    pub name: String,
    pub qty: i32,
    pub note: Option<String>,
    pub kind: Kind,
}

impl Callbacks for Special {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .inherit::<Thing>()
            .skip_callback(Point::BeforeSave, "first")
            .before_save(|_| {
                log("special.bs");
                Ok(())
            })
            .after_find(|row| log(&format!("special.find:{}", row.name)));
    }
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    take();

    // SavedChanges: a create compares with nil, an update with the stored row.
    let t = Thing::new()
        .set(Thing::name, "a")
        .set(Thing::qty, 2)
        .create()
        .on(db)
        .await?;
    assert_eq!(
        take(),
        [
            "thing.bs:first",
            "thing.bs:name=Some(\"a\")",
            "thing.as:created=true qty=Some((None, Some(2))) before=None cols=[\"id\", \"name\", \"qty\"]",
        ]
    );
    let t = t.change().set(Thing::qty, 3).update().on(db).await?;
    assert_eq!(
        take(),
        [
            "thing.bs:first",
            "thing.bs:name=Some(\"a\")",
            "thing.as:created=false qty=Some((Some(2), Some(3))) before=Some(2) cols=[\"qty\"]",
        ]
    );
    t.change().set(Thing::name, "b").update().on(db).await?;
    assert_eq!(
        take(),
        [
            "thing.bs:first",
            "thing.bs:name=Some(\"b\")",
            "thing.as:created=false qty=None before=Some(3) cols=[\"name\"]",
        ]
    );

    // A subtype takes the base's callbacks first, skips one by name, then its own.
    let s = Special::new()
        .set(Special::name, "s")
        .set(Special::qty, 1)
        .create()
        .on(db)
        .await?;
    assert_eq!(
        take(),
        [
            "thing.bs:name=Some(\"s\")",
            "special.bs",
            "thing.as:created=true qty=Some((None, Some(1))) before=None cols=[\"id\", \"name\", \"qty\", \"kind\"]",
        ]
    );
    // The base is untouched by the subtype's skip.
    Thing::new()
        .set(Thing::name, "c")
        .set(Thing::qty, 1)
        .create()
        .on(db)
        .await?;
    assert_eq!(take().first().map(String::as_str), Some("thing.bs:first"));

    // Loading: the base's after_find, then the subtype's.
    Special::filter(Special::name.eq("s"))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(take(), ["thing.find:s", "special.find:s"]);
    // Destroy.
    s.destroy().on(db).await?;
    assert_eq!(take(), ["thing.bd:s"]);
    Ok(())
}

#[tokio::test]
async fn both_dialects() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &["CREATE TABLE xi_ci_things (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, qty INTEGER NOT NULL, note TEXT, kind TEXT)"],
    )
    .await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_callback_inherit: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_ci_things",
            "CREATE TABLE xi_ci_things (id bigserial PRIMARY KEY, name text NOT NULL, qty integer NOT NULL, note text, kind text)",
        ],
    )
    .await?;
    raw::execute("DROP TABLE xi_ci_things")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
