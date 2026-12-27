//! `dependent = destroy_async` (Rails `DestroyAssociationAsyncJob`). The
//! children are destroyed after the owner's transaction commits, by a job the pool's `AsyncDestroyer`
//! takes; a rolled back owner enqueues nothing; with no destroyer the job runs at once after the commit.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, AsyncDestroyer, ConnectOptions, DestroyJob};

#[model(table_name = "xc_da_yards")]
#[has_many(pegs: Peg, foreign_key = yard_id, dependent = destroy_async)]
pub struct Yard {
    pub id: Id<Yard>,
    pub name: String,
}

#[model(table_name = "xc_da_pegs")]
pub struct Peg {
    pub id: Id<Peg>,
    pub yard_id: Option<Id<Yard>>,
}

const fn never(_: &Keep) -> bool {
    false
}

const fn always(_: &Allow) -> bool {
    true
}

/// `ensuring_owner_was`: the job fails while the owner exists and the answer is false.
#[model(table_name = "xc_da_yards")]
#[has_many(pegs: Peg, foreign_key = yard_id, dependent = destroy_async, ensuring_owner_was = never)]
pub struct Keep {
    pub id: Id<Keep>,
    pub name: String,
}

/// The same, with an answer of true.
#[model(table_name = "xc_da_yards")]
#[has_many(pegs: Peg, foreign_key = yard_id, dependent = destroy_async, ensuring_owner_was = always)]
pub struct Allow {
    pub id: Id<Allow>,
    pub name: String,
}

/// `through`: the job destroys the labels, one job for every two; the join rows stay.
#[model(table_name = "xc_da_yards", destroy_async_batch_size = 2)]
#[has_many(taggings: Tagging, foreign_key = yard_id)]
#[has_many(labels: Label, through = taggings, source = label, dependent = destroy_async)]
pub struct Tagged {
    pub id: Id<Tagged>,
    pub name: String,
}

#[model(table_name = "xc_da_taggings")]
#[belongs_to(label: Label, foreign_key = label_id)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub yard_id: Option<i64>,
    pub label_id: Option<Id<Label>>,
}

#[model(table_name = "xc_da_labels")]
pub struct Label {
    pub id: Id<Label>,
    pub name: String,
}

/// `belongs_to`: destroying the leaf destroys its tree, whose own leaves go by a job too.
#[model(table_name = "xc_da_pegs")]
#[belongs_to(tree: Tree, foreign_key = yard_id, dependent = destroy_async)]
pub struct Leaf {
    pub id: Id<Leaf>,
    pub yard_id: Option<Id<Tree>>,
}

#[model(table_name = "xc_da_yards")]
#[has_many(leaves: Leaf, foreign_key = yard_id, dependent = destroy_async)]
pub struct Tree {
    pub id: Id<Tree>,
    pub name: String,
}

/// A polymorphic `belongs_to`: the job destroys the row of the class the type column names.
#[model(table_name = "xc_da_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Yard, Label, dependent = destroy_async)]
    pub subject: Subject,
}

/// The app's queue: keeps the jobs until a worker runs them.
#[derive(Default)]
struct Queue(Mutex<Vec<DestroyJob>>);

impl AsyncDestroyer for Queue {
    fn enqueue(&self, job: DestroyJob) -> Result<()> {
        self.0.lock().unwrap().push(job);
        Ok(())
    }
}

impl Queue {
    fn take(&self) -> Vec<DestroyJob> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// Over a `through` the targets go, in jobs of `destroy_async_batch_size` keys.
async fn through(db: &Db, queue: &Queue) {
    let owner = Tagged::new()
        .set(Tagged::name, "tagged")
        .create()
        .on(db)
        .await
        .unwrap();
    for name in ["a", "b", "c"] {
        let label = Label::new()
            .set(Label::name, name)
            .create()
            .on(db)
            .await
            .unwrap();
        Tagging::new()
            .set(Tagging::yard_id, *owner.id.get())
            .set(Tagging::label_id, label.id)
            .create()
            .on(db)
            .await
            .unwrap();
    }
    owner.destroy().on(db).await.unwrap();
    let jobs = queue.take();
    let sizes: Vec<_> = jobs
        .iter()
        .map(|job| (job.model(), job.ids().len()))
        .collect();
    assert_eq!(sizes, [("Label", 2), ("Label", 1)]);
    assert_eq!(Label::query().count().on(db).await.unwrap(), 3);
    for job in jobs {
        job.run(db).await.unwrap();
    }
    assert_eq!(Label::query().count().on(db).await.unwrap(), 0);
    assert_eq!(Tagging::query().count().on(db).await.unwrap(), 3);
}

/// The target of a `belongs_to`, and the rest of its own `destroy_async` children after it.
async fn belongs_to(db: &Db, queue: &Queue) {
    let tree = Tree::new()
        .set(Tree::name, "tree")
        .create()
        .on(db)
        .await
        .unwrap();
    let mut leaves = Vec::new();
    for _ in 0..2 {
        let leaf = Leaf::new().set(Leaf::yard_id, tree.id);
        leaves.push(leaf.create().on(db).await.unwrap());
    }
    let first = leaves.remove(0);
    first.destroy().on(db).await.unwrap();
    let mut models = Vec::new();
    loop {
        let jobs = queue.take();
        if jobs.is_empty() {
            break;
        }
        for job in jobs {
            models.push((job.model(), job.run(db).await.unwrap()));
        }
    }
    assert_eq!(models, [("Tree", 1), ("Leaf", 1)]);
    assert!(!Tree::filter(Tree::id.eq(tree.id))
        .exists()
        .on(db)
        .await
        .unwrap());
    assert!(!Leaf::filter(Leaf::yard_id.eq(tree.id))
        .exists()
        .on(db)
        .await
        .unwrap());

    // No target, no job.
    let lone = Leaf::new().create().on(db).await.unwrap();
    lone.destroy().on(db).await.unwrap();
    assert!(queue.take().is_empty());
}

async fn polymorphic(db: &Db, queue: &Queue) {
    let label = Label::new()
        .set(Label::name, "noted")
        .create()
        .on(db)
        .await
        .unwrap();
    let note = Note::new()
        .set(Note::subject, label.id)
        .create()
        .on(db)
        .await
        .unwrap();
    note.destroy().on(db).await.unwrap();
    let jobs = queue.take();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].model(), "Label");
    assert_eq!(Label::query().count().on(db).await.unwrap(), 1);
    for job in jobs {
        job.run(db).await.unwrap();
    }
    assert_eq!(Label::query().count().on(db).await.unwrap(), 0);
}

async fn setup(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
}

async fn yard_with_pegs(db: &Db, name: &str, n: usize) -> Yard {
    let y = Yard::new()
        .set(Yard::name, name)
        .create()
        .on(db)
        .await
        .unwrap();
    for _ in 0..n {
        Peg::new()
            .set(Peg::yard_id, y.id)
            .create()
            .on(db)
            .await
            .unwrap();
    }
    y
}

async fn run(url: &str, ddl: &[&str]) {
    let plain = Db::connect(url).await.unwrap();
    setup(&plain, ddl).await;

    // No destroyer registered: the job runs in process right after the commit.
    let y = yard_with_pegs(&plain, "inline", 2).await;
    y.destroy().on(&plain).await.unwrap();
    assert_eq!(Peg::query().count().on(&plain).await.unwrap(), 0);

    // A registered queue takes the job; the children stay until a worker runs it.
    let queue = Arc::new(Queue::default());
    let db = Db::connect_with(ConnectOptions::new(url).async_destroyer(queue.clone()))
        .await
        .unwrap();
    let y = yard_with_pegs(&db, "queued", 3).await;
    y.destroy().on(&db).await.unwrap();
    assert!(!Yard::filter(Yard::name.eq("queued"))
        .exists()
        .on(&db)
        .await
        .unwrap());
    assert_eq!(
        Peg::query().count().on(&db).await.unwrap(),
        3,
        "children wait for the worker"
    );
    let jobs = std::mem::take(&mut *queue.0.lock().unwrap());
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        (jobs[0].model(), jobs[0].table(), jobs[0].ids().len()),
        ("Peg", "xc_da_pegs", 3)
    );
    for job in jobs {
        assert_eq!(job.run(&db).await.unwrap(), 3);
    }
    assert_eq!(Peg::query().count().on(&db).await.unwrap(), 0);

    // A rolled back owner enqueues nothing and keeps its children.
    let y = yard_with_pegs(&db, "rolled", 2).await;
    let out: Result<()> = db
        .transaction(async |tx| {
            y.clone().destroy().on(tx).await?;
            Err(Error::Configuration("rollback".into()))
        })
        .await;
    assert!(out.is_err());
    assert!(queue.0.lock().unwrap().is_empty());
    assert_eq!(Peg::query().count().on(&db).await.unwrap(), 2);

    // An owner that is there again when the job runs (here, recreated under its key) makes the job
    // fail, unless `ensuring_owner_was` answers true for it.
    let pegs_of = async |id: i64| {
        for _ in 0..2 {
            Peg::new()
                .set(Peg::yard_id, Id::new(id))
                .create()
                .on(&db)
                .await
                .unwrap();
        }
    };
    let plain_owner = yard_with_pegs(&db, "plain", 2).await;
    let plain_id = *plain_owner.id.get();
    plain_owner.destroy().on(&db).await.unwrap();
    let keep = Keep::new()
        .set(Keep::name, "keep")
        .create()
        .on(&db)
        .await
        .unwrap();
    let keep_id = *keep.id.get();
    pegs_of(keep_id).await;
    keep.destroy().on(&db).await.unwrap();
    let allow = Allow::new()
        .set(Allow::name, "allow")
        .create()
        .on(&db)
        .await
        .unwrap();
    let allow_id = *allow.id.get();
    pegs_of(allow_id).await;
    allow.destroy().on(&db).await.unwrap();
    let jobs = queue.take();
    assert_eq!(jobs.len(), 3);
    for id in [plain_id, keep_id, allow_id] {
        raw::execute(&format!(
            "INSERT INTO xc_da_yards (id, name) VALUES ({id}, 'back')"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
    }
    let mut outcomes = Vec::new();
    for job in jobs {
        outcomes.push(job.run(&db).await);
    }
    for (outcome, owner) in outcomes.iter().zip(["Yard", "Keep"]) {
        let error = outcome.as_ref().unwrap_err();
        assert!(
            matches!(error, Error::OwnerNotDestroyed { model } if *model == owner),
            "{error:?}"
        );
        assert_eq!(error.label(), "owner_not_destroyed");
    }
    assert!(matches!(outcomes[2], Ok(2)), "{:?}", outcomes[2]);
    for (id, left) in [(plain_id, 2), (keep_id, 2), (allow_id, 0)] {
        let pegs = Peg::filter(Peg::yard_id.eq(Id::new(id)));
        assert_eq!(pegs.count().on(&db).await.unwrap(), left);
        raw::execute(&format!("DELETE FROM xc_da_pegs WHERE yard_id = {id}"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }

    through(&db, &queue).await;
    belongs_to(&db, &queue).await;
    polymorphic(&db, &queue).await;

    // One committed transaction, one job per destroyed owner, queued after the commit.
    db.transaction(async |tx| {
        y.destroy().on(tx).await?;
        assert!(
            queue.0.lock().unwrap().is_empty(),
            "nothing is queued before the commit"
        );
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    assert_eq!(queue.0.lock().unwrap().len(), 1);
    // An owner with no children enqueues nothing.
    let lonely = yard_with_pegs(&db, "lonely", 0).await;
    lonely.destroy().on(&db).await.unwrap();
    assert_eq!(queue.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn sqlite_destroy_async() {
    let dir = scratch::path(format!("xc_da_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}/da.sqlite3?mode=rwc", dir.display());
    run(
        &url,
        &[
            "CREATE TABLE xc_da_yards (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xc_da_pegs (id INTEGER PRIMARY KEY AUTOINCREMENT, yard_id INTEGER)",
            "CREATE TABLE xc_da_labels (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xc_da_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, yard_id INTEGER, label_id INTEGER)",
            "CREATE TABLE xc_da_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, subject_type TEXT, subject_id INTEGER)",
        ],
    )
    .await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn postgres_destroy_async() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    run(
        &url,
        &[
            "DROP TABLE IF EXISTS xc_da_notes, xc_da_taggings, xc_da_labels, xc_da_pegs, xc_da_yards",
            "CREATE TABLE xc_da_yards (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xc_da_pegs (id bigserial PRIMARY KEY, yard_id bigint)",
            "CREATE TABLE xc_da_labels (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xc_da_taggings (id bigserial PRIMARY KEY, yard_id bigint, label_id bigint)",
            "CREATE TABLE xc_da_notes (id bigserial PRIMARY KEY, subject_type text, subject_id bigint)",
        ],
    )
    .await;
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE xc_da_notes, xc_da_taggings, xc_da_labels, xc_da_pegs, xc_da_yards")
        .run()
        .on(&db)
        .await
        .unwrap();
}
