//! What a callback writes to the row of the write it belongs to is in the record that write returns, as in Rails,
//! whose callbacks write through that record.
use loco_orm::exec::{Lockable, Suits};
use loco_orm::prelude::*;
use loco_orm::{Dialect, Executor, Op, Primary, Transaction};

use super::{run, targets};

#[model(table_name = "ih_shelves", callbacks)]
#[has_many(notes: Note, foreign_key = shelf_id)]
#[has_one(note: Note, foreign_key = shelf_id)]
pub struct Shelf {
    pub id: Id<Shelf>,
    pub name: String,
}

impl Callbacks for Shelf {}

/// Its `at` says in which callback it writes `title`.
#[model(table_name = "ih_notes", callbacks)]
#[belongs_to(shelf: Shelf)]
pub struct Note {
    pub id: Id<Note>,
    pub shelf_id: Option<Id<Shelf>>,
    pub at: String,
    pub title: Option<String>,
    pub hits: i64,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(updated)]
    pub updated_at: Timestamp,
}

type Work<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = Result<T>> + Send + 'a>>;

impl Note {
    fn due(&self, at: &str) -> bool {
        self.at == at && self.title.is_none()
    }
    async fn write(&self, at: &str, db: &(impl Executor + Sync)) -> Result<()> {
        if self.due(at) {
            let title = Some(format!("set in {at}"));
            let change = self.clone().change().set(Self::title, title);
            change.update_in_hook().on(db).await?;
        }
        Ok(())
    }
}

impl Callbacks for Note {
    async fn after_write<E: Executor>(&self, _op: Op, db: &E) -> Result<()> {
        self.write("after_write", db).await
    }
    async fn after_write_in<E: Primary + Lockable>(&self, _op: Op, db: &E) -> Result<()> {
        // What `after_write` wrote is seen here: Rails runs both on one record.
        if self.at == "after_write" {
            assert_eq!(self.title.as_deref(), Some("set in after_write"));
        }
        self.write("after_write_in", db).await
    }
    async fn before_commit_in(&self, _op: Op, tx: &Transaction<'_>) -> Result<()> {
        if self.due("update_columns") {
            let title = Some("set in update_columns".to_owned());
            let change = self.clone().change().set(Self::title, title);
            change.update_columns().on(tx).await?;
        }
        self.write("before_commit_in", tx).await
    }
    async fn after_commit_in(&self, _op: Op, db: &Db) -> Result<()> {
        if self.due("after_commit_in") {
            let title = Some("set in after_commit_in".to_owned());
            let change = self.clone().change().set(Self::title, title);
            let write: Work<'_, Self> = Box::pin(change.update().on(db).into_future());
            write.await?;
        }
        Ok(())
    }
}

const HOOKS: [&str; 5] = [
    "after_write",
    "after_write_in",
    "before_commit_in",
    "update_columns",
    "after_commit_in",
];

async fn dbs(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let (key, time) = match db.dialect() {
            Dialect::Postgres => ("bigserial PRIMARY KEY", "timestamptz"),
            _ => ("INTEGER PRIMARY KEY", "datetime"),
        };
        run(
            &db,
            &format!("CREATE TABLE ih_shelves (id {key}, name text NOT NULL)"),
        )
        .await;
        run(&db, &format!("CREATE TABLE ih_notes (id {key}, shelf_id bigint, at text NOT NULL, title text, hits bigint NOT NULL DEFAULT 0, lock_version integer NOT NULL DEFAULT 0, updated_at {time} NOT NULL)")).await;
        out.push(db);
    }
    out
}

/// `made` says what the database says, and is not stale.
async fn current(made: Note, how: &str, db: &Db) {
    assert_eq!(
        made.title.as_deref(),
        Some(format!("set in {}", made.at).as_str()),
        "{how}"
    );
    let stored = Note::find(made.id).on(db).await.unwrap();
    assert_eq!(made, stored, "{how} {}", made.at);
    let hits = made.hits + 1;
    let again = made.change().set(Note::hits, hits).update().on(db).await;
    assert_eq!(again.unwrap().hits, hits, "{how}");
}

macro_rules! note {
    ($at:expr) => {
        Note::new().set(Note::at, $at).set(Note::hits, 0)
    };
}

#[tokio::test]
async fn a_create_returns_what_its_callbacks_wrote() {
    for db in dbs("own_tx_in_hand").await {
        for at in HOOKS {
            current(note!(at).create().on(&db).await.unwrap(), "create", &db).await;
        }
        db.close().await;
    }
}

#[tokio::test]
async fn an_update_returns_what_its_callbacks_wrote() {
    for db in dbs("own_tx_in_hand_update").await {
        for at in HOOKS {
            let quiet = note!("").create().on(&db).await.unwrap();
            let change = quiet.change().set(Note::at, at).set(Note::hits, 5);
            let saved = change.clone().update().on(&db).await.unwrap();
            assert_eq!(saved.hits, 5);
            current(saved, "update", &db).await;

            let quiet = note!("").create().on(&db).await.unwrap();
            let saved = quiet
                .change()
                .set(Note::at, at)
                .update_saved()
                .on(&db)
                .await;
            current(saved.unwrap().into_record(), "update_saved", &db).await;

            // Nothing differs: no statement of its own, the callbacks run all the same.
            let still = note!("").create().on(&db).await.unwrap();
            let still = still
                .change()
                .set(Note::at, at)
                .update_columns()
                .on(&db)
                .await;
            let same = still.unwrap().change().update().on(&db).await.unwrap();
            current(same, "update of nothing", &db).await;
        }
        db.close().await;
    }
}

#[tokio::test]
async fn an_association_returns_what_the_callbacks_wrote() {
    for db in dbs("own_tx_in_hand_assoc").await {
        let shelf = Shelf::new()
            .set(Shelf::name, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        for at in HOOKS {
            let made = shelf.assoc(Shelf::notes).create(note!(at)).on(&db).await;
            current(made.unwrap(), "has_many create", &db).await;
            let made = shelf.assoc(Shelf::note).create(note!(at)).on(&db).await;
            current(made.unwrap(), "has_one create", &db).await;

            let loose = note!("").create().on(&db).await.unwrap();
            let loose = loose
                .change()
                .set(Note::at, at)
                .update_columns()
                .on(&db)
                .await
                .unwrap();
            let pushed = shelf.assoc(Shelf::notes).push(&loose).on(&db).await;
            current(pushed.unwrap(), "push", &db).await;
        }
        db.close().await;
    }
}

/// A `touch` ends in a commit too.
#[tokio::test]
async fn a_touch_returns_what_its_callbacks_wrote() {
    for db in dbs("own_tx_in_hand_touch").await {
        for at in ["before_commit_in", "update_columns", "after_commit_in"] {
            let quiet = note!("").create().on(&db).await.unwrap();
            let quiet = quiet
                .change()
                .set(Note::at, at)
                .update_columns()
                .on(&db)
                .await;
            current(quiet.unwrap().touch().on(&db).await.unwrap(), "touch", &db).await;
        }
        db.close().await;
    }
}

/// In a transaction that goes on, the callbacks before the commit show; the others have not run yet.
#[tokio::test]
async fn a_write_in_a_transaction_returns_what_ran_so_far() {
    async fn made(at: &str, tx: &impl Suits<<Note as loco_orm::Model>::Write>) -> Option<String> {
        note!(at).create().on(tx).await.unwrap().title
    }
    for db in dbs("own_tx_in_hand_open").await {
        let tx = db.begin().await.unwrap();
        assert_eq!(
            made("after_write", &tx).await.as_deref(),
            Some("set in after_write")
        );
        assert_eq!(made("before_commit_in", &tx).await, None);
        tx.commit().await.unwrap();
        let titles = Note::query()
            .order(Note::id.asc())
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(titles[1].title.as_deref(), Some("set in before_commit_in"));
        db.close().await;
    }
}

/// A child whose callback fails after its `INSERT` is not left behind, whichever writer made it.
#[model(table_name = "ih_notes", callbacks)]
#[belongs_to(shelf: Shelf)]
pub struct Refused {
    pub id: Id<Refused>,
    pub shelf_id: Option<Id<Shelf>>,
    pub at: String,
    pub hits: i64,
    #[timestamp(updated)]
    pub updated_at: Timestamp,
}

impl Callbacks for Refused {
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        if self.at == "after_write" {
            return Err(loco_orm::Error::Configuration("after_write".into()));
        }
        Ok(())
    }
    async fn before_commit_in(&self, _op: Op, _tx: &Transaction<'_>) -> Result<()> {
        if self.at == "before_commit_in" {
            return Err(loco_orm::Error::Configuration("before_commit_in".into()));
        }
        Ok(())
    }
}

#[model(table_name = "ih_shelves")]
#[has_many(notes: Refused, foreign_key = shelf_id)]
#[has_one(note: Refused, foreign_key = shelf_id)]
pub struct Rack {
    pub id: Id<Rack>,
    pub name: String,
}

#[tokio::test]
async fn an_association_write_is_one_transaction_with_its_callbacks() {
    for db in dbs("own_tx_in_hand_atomic").await {
        let rack = Rack::new()
            .set(Rack::name, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        for at in ["after_write", "before_commit_in"] {
            let new = || Refused::new().set(Refused::at, at).set(Refused::hits, 0);
            let many = rack.assoc(Rack::notes).create(new()).on(&db).await;
            assert!(many.is_err(), "has_many create: {at}");
            let one = rack.assoc(Rack::note).create(new()).on(&db).await;
            assert!(one.is_err(), "has_one create: {at}");
            assert_eq!(Refused::query().count().on(&db).await.unwrap(), 0, "{at}");
        }
        db.close().await;
    }
}
