//! Table names shaped at the macro (`table_prefix`, `table_suffix`, `singular`:
//! Rails `table_name_prefix`, `table_name_suffix`, `pluralize_table_names = false`) and a draft
//! built from a stored record (`Model::new_from`, Rails `dup`) or cloned (Rails `clone` of a new
//! record). SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §150.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use loco_orm::Model;
use loco_orm::TxOptions;

#[model(table_prefix = "be_", table_suffix = "_x")]
pub struct Widget {
    pub id: Id<Widget>,
    pub name: String,
}

#[model(singular, table_prefix = "be_")]
pub struct Gadget {
    pub id: Id<Gadget>,
    pub name: String,
}

const fn bolts() -> i32 {
    7
}

#[model(table_name = "be_parts")]
pub struct Part {
    pub id: Id<Part>,
    pub name: String,
    #[column(default, initial = bolts)]
    pub bolts: Option<i32>,
}

#[model(table_name = "be_ignored", ignored_columns = ["secret", "other"])]
pub struct BeIgnored {
    pub id: Id<BeIgnored>,
    pub name: String,
}

#[model(table_name = "be_logs")]
pub struct Log {
    pub id: Id<Log>,
    pub note: String,
}

/// `be_notes.body` as a document in a `text` column.
#[model(table_name = "be_notes")]
pub struct NoteDoc {
    pub id: Id<NoteDoc>,
    pub body: loco_orm::AsText<loco_orm::Json<Vec<i32>>>,
}

#[model(table_name = "be_notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

impl Callbacks for Note {
    // Rails `before_save { Log.create!(..); throw :abort }`: the hook writes, then stops the save.
    async fn before_save_in<E: loco_orm::Primary>(
        draft: &mut Draft<'_, Self>,
        op: Op,
        db: &E,
    ) -> Result<()> {
        Log::new().set(Log::note, "hook").create().on(db).await?;
        if op == Op::Update {
            return Err(Error::aborted::<Self>(op));
        }
        let _ = draft;
        Ok(())
    }
}

#[model(table_name = "be_stamps", callbacks)]
pub struct Stamp {
    pub id: Id<Stamp>,
    pub title: Option<String>,
}

impl Callbacks for Stamp {
    // Rails `before_commit { update(title: ..) }`: a write inside the committing transaction.
    async fn before_commit_in(&self, op: Op, tx: &loco_orm::Transaction<'_>) -> Result<()> {
        if op == Op::Create {
            self.clone()
                .change()
                .set(Self::title, "before".to_owned())
                .update()
                .on(tx)
                .await?;
        }
        Ok(())
    }
}

thread_local! {
    static PROBE: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn probe_log() -> Vec<String> {
    PROBE.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

fn probe_push(entry: String) {
    PROBE.with(|p| p.borrow_mut().push(entry));
}

#[model(table_name = "be_probes", callbacks)]
pub struct Probe {
    pub id: Id<Probe>,
    pub title: String,
}

impl Callbacks for Probe {
    // `parent` writes a `child` from the hook; `boom` aborts the commit.
    async fn before_commit_in(&self, _op: Op, tx: &loco_orm::Transaction<'_>) -> Result<()> {
        probe_push(format!("before:{}", self.title));
        if self.title == "boom" {
            return Err(Error::aborted::<Self>(Op::Create));
        }
        if self.title == "parent" {
            let write: std::pin::Pin<Box<dyn std::future::Future<Output = Result<_>> + Send + '_>> =
                Box::pin(
                    Self::new()
                        .set(Self::title, "child")
                        .create()
                        .on(tx)
                        .into_future(),
                );
            write.await?;
        }
        Ok(())
    }

    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn after_commit_in(&self, _op: Op, _db: &Db) -> Result<()> {
        probe_push(format!("after:{}", self.title));
        Ok(())
    }
}

const SQLITE_DDL: [&str; 7] = [
    "CREATE TABLE be_probes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE be_stamps (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT)",
    "CREATE TABLE be_logs (id INTEGER PRIMARY KEY AUTOINCREMENT, note TEXT NOT NULL)",
    "CREATE TABLE be_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL)",
    "CREATE TABLE be_widgets_x (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE be_gadget (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE be_parts (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, bolts INTEGER DEFAULT 7)",
];

const POSTGRES_DDL: [&str; 14] = [
    "DROP TABLE IF EXISTS be_probes",
    "CREATE TABLE be_probes (id bigserial PRIMARY KEY, title text NOT NULL)",
    "DROP TABLE IF EXISTS be_stamps",
    "CREATE TABLE be_stamps (id bigserial PRIMARY KEY, title text)",
    "DROP TABLE IF EXISTS be_logs",
    "DROP TABLE IF EXISTS be_notes",
    "CREATE TABLE be_logs (id bigserial PRIMARY KEY, note text NOT NULL)",
    "CREATE TABLE be_notes (id bigserial PRIMARY KEY, body text NOT NULL)",
    "DROP TABLE IF EXISTS be_widgets_x",
    "DROP TABLE IF EXISTS be_gadget",
    "DROP TABLE IF EXISTS be_parts",
    "CREATE TABLE be_widgets_x (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE be_gadget (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE be_parts (id bigserial PRIMARY KEY, name text NOT NULL, bolts integer DEFAULT 7)",
];

#[test]
fn table_names_follow_the_macro_settings() {
    assert_eq!(<Widget as Model>::TABLE, "be_widgets_x");
    assert_eq!(<Gadget as Model>::TABLE, "be_gadget");
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let sql = Widget::query().select(Widget::id).to_sql(d).unwrap();
        assert_eq!(sql, r#"SELECT "be_widgets_x"."id" FROM "be_widgets_x""#);
        let sql = Gadget::query().select(Gadget::id).to_sql(d).unwrap();
        assert_eq!(sql, r#"SELECT "be_gadget"."id" FROM "be_gadget""#);
    }
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    // A name-only table round trip, so the derived names are real tables.
    let widget = Widget::new().set(Widget::name, "w").create().on(db).await?;
    assert_eq!(Widget::find(widget.id).on(db).await?.name, "w");
    let gadget = Gadget::new().set(Gadget::name, "g").create().on(db).await?;
    assert_eq!(Gadget::find(gadget.id).on(db).await?.name, "g");

    // `new_from` copies every column but the key; a column equal to its initial value is not a change.
    let part = Part::new()
        .set(Part::name, "a")
        .set(Part::bolts, 9)
        .create()
        .on(db)
        .await?;
    let copy = Part::new_from(&part);
    assert!(copy.will_save_change_to(Part::name));
    assert!(copy.will_save_change_to(Part::bolts));
    let saved = copy.clone().create().on(db).await?;
    assert_ne!(saved.id, part.id);
    assert_eq!(Part::find(saved.id).on(db).await?.bolts, Some(9));
    let fresh = Part::new().set(Part::name, "b");
    assert!(!fresh.will_save_change_to(Part::bolts));
    assert!(fresh.clone().will_save_change_to(Part::name));

    // `before_save_in` gets a primary executor: a create keeps the hook's row; one of an update the
    // hook aborts stays in the transaction the update joins, and goes back in one nothing joins.
    let note = Note::new().set(Note::body, "n").create().on(db).await?;
    assert_eq!(Log::query().count().on(db).await?, 1);
    for (joinable, logged) in [(true, 2), (false, 1)] {
        let tx = db.begin_with(TxOptions::new().joinable(joinable)).await?;
        let refused = note
            .change()
            .set(Note::body, "m".to_owned())
            .update()
            .on(&tx)
            .await;
        assert!(refused.is_err());
        assert_eq!(Log::query().count().on(&tx).await?, logged);
        tx.rollback().await?;
    }

    // `before_commit_in` writes inside the committing transaction: the row is stored with the
    // hook's value when the transaction commits.
    let stamp = db
        .transaction::<_, _, loco_orm::Error>(async |tx| Stamp::new().create().on(tx).await)
        .await?;
    assert_eq!(
        Stamp::find(stamp.id).on(db).await?.title.as_deref(),
        Some("before")
    );

    // `cast::<T>(e)` reads an expression as another SQL type: a 32-bit column joins a 64-bit key.
    let widened = Part::query()
        .select(loco_orm::sql::cast::<i64, _>(Part::bolts))
        .all()
        .on(db)
        .await?;
    assert_eq!(widened.iter().flatten().copied().max(), Some(9));

    statement_transaction_ids(db).await?;
    after_all_commit_blocks(db).await?;
    text_document_compare(db).await?;
    commit_hook_negatives(db).await
}

/// `StatementEvent::transaction` is `None` outside a block and the `Started` id inside one;
/// a nested savepoint's statements carry the savepoint's own id.
async fn statement_transaction_ids(db: &Db) -> Result<()> {
    use std::sync::{Arc, Mutex};
    let seen: Arc<Mutex<Vec<(bool, Option<u64>)>>> = Arc::default();
    let started: Arc<Mutex<Vec<u64>>> = Arc::default();
    let (sink, ids) = (seen.clone(), started.clone());
    db.on_statement(move |e| {
        if e.sql().contains("COUNT(*)") {
            sink.lock()
                .unwrap()
                .push((e.is_transaction_control(), e.transaction()));
        }
    });
    db.on_transaction(move |e| {
        if let loco_orm::TransactionEvent::Started { id, .. } = e {
            ids.lock().unwrap().push(*id);
        }
    });
    Part::query().count().on(db).await?;
    db.transaction::<_, _, loco_orm::Error>(async |tx| Part::query().count().on(tx).await)
        .await?;
    let seen = seen.lock().unwrap().clone();
    let started = started.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].1, None);
    assert_eq!(started.len(), 1);
    assert_eq!(seen[1].1, Some(started[0]));
    Ok(())
}

/// A `Json` document over a `text` column compares as text (`serialized-where-text`): on
/// PostgreSQL a `jsonb` parameter would be `text = jsonb`.
async fn text_document_compare(db: &Db) -> Result<()> {
    use loco_orm::{AsText, Json};
    NoteDoc::new()
        .set(NoteDoc::body, AsText(Json(vec![1, 2])))
        .create()
        .on(db)
        .await?;
    NoteDoc::new()
        .set(NoteDoc::body, AsText(Json(vec![3])))
        .create()
        .on(db)
        .await?;
    let found = NoteDoc::query()
        .filter(NoteDoc::body.eq(AsText(Json(vec![1, 2]))))
        .all()
        .on(db)
        .await?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].body.0 .0, vec![1, 2]);
    let either = NoteDoc::query()
        .filter(NoteDoc::body.in_list([AsText(Json(vec![3])), AsText(Json(vec![9]))]))
        .count()
        .on(db)
        .await?;
    assert_eq!(either, 1);
    Ok(())
}

/// `after_all_commit` runs once every named block committed; a rollback of any drops it, and
/// with no block it runs at once.
async fn after_all_commit_blocks(db: &Db) -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let n = Arc::new(AtomicUsize::new(0));
    let bump = |n: &Arc<AtomicUsize>| {
        let n = n.clone();
        move || {
            n.fetch_add(1, Ordering::SeqCst);
        }
    };
    loco_orm::after_all_commit(&[], bump(&n));
    assert_eq!(n.load(Ordering::SeqCst), 1);
    let (mut inside, mut between) = (0, 0);
    db.transaction::<_, _, loco_orm::Error>(async |outer| {
        outer
            .transaction::<_, _, loco_orm::Error>(async |sp| {
                loco_orm::after_all_commit(&[outer, sp], bump(&n));
                inside = n.load(Ordering::SeqCst);
                Ok(())
            })
            .await?;
        between = n.load(Ordering::SeqCst);
        Ok(())
    })
    .await?;
    assert_eq!((inside, between, n.load(Ordering::SeqCst)), (1, 1, 2));
    db.transaction::<_, _, loco_orm::Error>(async |outer| {
        loco_orm::after_all_commit(&[outer], bump(&n));
        outer.set_rollback_only();
        Ok(())
    })
    .await?;
    assert_eq!(n.load(Ordering::SeqCst), 2);
    Ok(())
}

/// `before_commit_in` / `after_commit_in` under rollback, nesting, dedupe and hook-made writes.
async fn commit_hook_negatives(db: &Db) -> Result<()> {
    probe_log();
    // (a) a rolled-back transaction fires neither hook and keeps no row.
    let tx = db.begin().await?;
    Probe::new().set(Probe::title, "a").create().on(&tx).await?;
    tx.rollback().await?;
    assert_eq!(probe_log(), Vec::<String>::new());
    assert_eq!(Probe::query().count().on(db).await?, 0);

    // (b) an `Err` from `before_commit_in` aborts the commit: the rows an earlier hook wrote
    // (`parent` writes `child`) and the transaction's own are undone, and no `after` runs.
    let aborted = db
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            Probe::new()
                .set(Probe::title, "parent")
                .create()
                .on(tx)
                .await?;
            Probe::new()
                .set(Probe::title, "boom")
                .create()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    assert!(aborted.is_err());
    assert_eq!(probe_log(), ["before:parent", "before:boom"]);
    assert_eq!(Probe::query().count().on(db).await?, 0);

    // (c) a savepoint inside a transaction fires `after_commit_in` once, at the outermost commit.
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        tx.transaction::<_, _, loco_orm::Error>(async |sp| {
            Probe::new().set(Probe::title, "n").create().on(sp).await?;
            Ok(())
        })
        .await?;
        assert_eq!(probe_log(), Vec::<String>::new());
        Ok(())
    })
    .await?;
    assert_eq!(probe_log(), ["before:n", "after:n"]);
    // ... and not at all when the outer transaction rolls back.
    let outer = db
        .transaction::<_, (), loco_orm::Error>(async |tx| {
            tx.transaction::<_, _, loco_orm::Error>(async |sp| {
                Probe::new().set(Probe::title, "m").create().on(sp).await?;
                Ok(())
            })
            .await?;
            Err(Error::aborted::<Probe>(Op::Create))
        })
        .await;
    assert!(outer.is_err());
    assert_eq!(probe_log(), Vec::<String>::new());
    assert_eq!(
        Probe::query()
            .filter(Probe::title.eq("m"))
            .count()
            .on(db)
            .await?,
        0
    );

    // (d) once per row: a create followed by two updates of the same row runs each hook once.
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        let row = Probe::new().set(Probe::title, "d").create().on(tx).await?;
        let row = row
            .change()
            .set(Probe::title, "d1".to_owned())
            .update()
            .on(tx)
            .await?;
        row.change()
            .set(Probe::title, "d2".to_owned())
            .update()
            .on(tx)
            .await?;
        Ok(())
    })
    .await?;
    assert_eq!(probe_log(), ["before:d2", "after:d2"]);

    // (e) what a hook writes is queued with its `before_commit_in` cleared: `child` is stored and
    // gets its `after_commit_in`, but its `before_commit_in` does not run.
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        Probe::new()
            .set(Probe::title, "parent")
            .create()
            .on(tx)
            .await?;
        Ok(())
    })
    .await?;
    assert_eq!(
        probe_log(),
        ["before:parent", "after:parent", "after:child"]
    );
    assert_eq!(
        Probe::query()
            .filter(Probe::title.eq("child"))
            .count()
            .on(db)
            .await?,
        1
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("be_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE be_widgets_x",
        "DROP TABLE be_gadget",
        "DROP TABLE be_parts",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}

/// `rails_time` writes RFC 3339 with milliseconds and `Z`, a naive time as UTC.
#[test]
fn rails_time_writes_millis_and_z() {
    #[derive(serde::Serialize)]
    struct Row {
        #[serde(serialize_with = "loco_orm::rails_time::serialize")]
        at: chrono::NaiveDateTime,
        #[serde(serialize_with = "loco_orm::rails_time::serialize_opt")]
        maybe: Option<chrono::DateTime<chrono::Utc>>,
    }
    let at = chrono::NaiveDate::from_ymd_opt(2006, 8, 1)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .unwrap();
    let json = serde_json::to_string(&Row { at, maybe: None }).unwrap();
    assert_eq!(json, r#"{"at":"2006-08-01T00:00:00.000Z","maybe":null}"#);
}

/// `ignored_columns = [..]` reflects the names; `from_table` reads another table under
/// the model's name and an ignored-columns model lists its columns.
#[test]
fn ignored_columns_names_and_from_table() {
    assert_eq!(
        <BeIgnored as Model>::IGNORED_COLUMN_NAMES,
        ["secret", "other"]
    );
    let sql = BeIgnored::query()
        .from_table("be_ignored")
        .to_sql_inline(Dialect::Sqlite)
        .unwrap();
    assert_eq!(
        sql,
        r#"SELECT "be_ignored"."id", "be_ignored"."name" FROM "be_ignored" AS "be_ignored""#
    );
}
