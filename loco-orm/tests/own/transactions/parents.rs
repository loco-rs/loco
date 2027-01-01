//! What a write of a child does to a parent that is in memory: Rails' `target.increment!(count, touch: true)` runs its
//! `after_touch`, so its own `touch` parent is touched; and its lock version moves with the row's.
use loco_orm::{prelude::*, Callbacks, Chain, FixedClock, Graph, Op, Shared};

use super::*;

#[model(table_name = "pr_tops")]
#[has_many(mids: Mid, foreign_key = top_id)]
#[has_many(leaves: Leaf, foreign_key = top_id)]
pub struct Top {
    pub id: Id<Top>,
    #[lock_version]
    pub lock_version: i64,
    pub updated_at: Timestamp,
}

#[model(table_name = "pr_mids")]
#[belongs_to(top: Top, optional, touch)]
#[has_one(leaf: Leaf, foreign_key = mid_id)]
#[has_many(lows: Low, foreign_key = mid_id, inverse_of = mid)]
#[has_many(leaves: Leaf, foreign_key = mid_id)]
#[has_many(strangers: Low, foreign_key = mid_id, inverse_of = false)]
pub struct Mid {
    pub id: Id<Mid>,
    pub top_id: Option<Id<Top>>,
    pub lows_count: i64,
    #[lock_version]
    pub lock_version: i64,
    pub updated_at: Timestamp,
}

#[model(table_name = "pr_lows")]
#[belongs_to(mid: Mid, optional, touch, counter_cache = lows_count)]
pub struct Low {
    pub id: Id<Low>,
    pub mid_id: Option<Id<Mid>>,
}

#[model(table_name = "pr_leaves")]
#[has_many(notes: Note, foreign_key = leaf_id)]
#[has_many(own_notes: Note, foreign_key = leaf_id, autosave)]
pub struct Leaf {
    pub id: Id<Leaf>,
    pub top_id: Option<Id<Top>>,
    pub mid_id: Option<Id<Mid>>,
}

#[model(table_name = "pr_notes")]
#[belongs_to(leaf: Leaf, optional)]
pub struct Note {
    pub id: Id<Note>,
    pub leaf_id: Option<Id<Leaf>>,
    #[validate(presence)]
    pub text: Option<String>,
}

/// A child that only touches the middle row.
#[model(table_name = "pr_leaves")]
#[belongs_to(mid: Mid, optional, touch)]
pub struct Quiet {
    pub id: Id<Quiet>,
    pub mid_id: Option<Id<Mid>>,
}

/// A child whose last callback fails.
#[model(table_name = "pr_leaves", callbacks)]
#[belongs_to(top: Top, optional, touch)]
#[belongs_to(mid: Mid, optional, touch)]
pub struct Loud {
    pub id: Id<Loud>,
    pub top_id: Option<Id<Top>>,
    pub mid_id: Option<Id<Mid>>,
}

impl Callbacks for Loud {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_save(|_| Err(Error::aborted::<Self>(Op::Create)))
            .after_destroy(|_| Err(Error::aborted::<Self>(Op::Delete)));
    }
}

async fn worlds(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let now = "2025-01-01T00:00:00Z".parse().unwrap();
        let db = Db::connect_with(options.clock(FixedClock(now)))
            .await
            .unwrap();
        let (key, time) = match db.dialect() {
            Dialect::Postgres => ("bigserial PRIMARY KEY", "timestamptz"),
            _ => ("INTEGER PRIMARY KEY", "text"),
        };
        for sql in [
            format!("CREATE TABLE pr_tops (id {key}, lock_version bigint NOT NULL, updated_at {time} NOT NULL)"),
            format!("CREATE TABLE pr_mids (id {key}, top_id bigint, lows_count bigint NOT NULL DEFAULT 0, lock_version bigint NOT NULL, updated_at {time} NOT NULL)"),
            format!("CREATE TABLE pr_leaves (id {key}, top_id bigint, mid_id bigint)"),
            format!("CREATE TABLE pr_notes (id {key}, leaf_id bigint, text text)"),
            format!("CREATE TABLE pr_lows (id {key}, mid_id bigint)"),
            "INSERT INTO pr_tops (lock_version, updated_at) VALUES (0, '2020-01-01 00:00:00Z')".to_owned(),
            "INSERT INTO pr_mids (top_id, lows_count, lock_version, updated_at) VALUES (1, 1, 0, '2020-01-01 00:00:00Z')".to_owned(),
            "INSERT INTO pr_lows (mid_id) VALUES (1)".to_owned(),
        ] {
            run(&db, &sql).await;
        }
        out.push(db);
    }
    out
}

/// The lock version of the top (one per touch), then the count and the lock version of the middle row.
async fn state(db: &Db) -> (i64, i64, i64) {
    let top = Top::find(1).on(db).await.unwrap();
    let mid = Mid::find(1).on(db).await.unwrap();
    (top.lock_version, mid.lows_count, mid.lock_version)
}

#[tokio::test]
async fn a_child_written_through_its_parent_touches_the_grandparent() {
    for db in worlds("own_pr_owner").await {
        Low::new()
            .set(Low::mid_id, Id::new(1))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(state(&db).await, (0, 2, 1), "the parent is not in memory");
        let mid = Mid::find(1).on(&db).await.unwrap();
        mid.assoc(Mid::strangers)
            .create(Low::new())
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            state(&db).await,
            (0, 3, 2),
            "nothing says that the parent is this one"
        );
        let low = mid
            .assoc(Mid::lows)
            .create(Low::new())
            .on(&db)
            .await
            .unwrap();
        assert_eq!(state(&db).await, (1, 4, 3));
        mid.assoc(Mid::lows).destroy(&low).on(&db).await.unwrap();
        assert_eq!(state(&db).await, (2, 3, 4));
    }
}

#[tokio::test]
async fn a_graph_hands_back_the_lock_version_its_children_moved() {
    for db in worlds("own_pr_graph").await {
        let mid = Mid::find(1).on(&db).await.unwrap();
        let graph = Graph::of(&mid)
            .has_many(Mid::lows, Low::new())
            .has_many(Mid::lows, Low::new());
        let mid = graph.save().on(&db).await.unwrap();
        assert_eq!((mid.lows_count, mid.lock_version), (3, 2));
        // One touch for both, at the end of the transaction.
        assert_eq!(state(&db).await, (1, 3, 2));
        // The record is current: it can be written again.
        mid.change()
            .set(Mid::top_id, None)
            .update()
            .on(&db)
            .await
            .unwrap();

        let new = Graph::create(Top::new())
            .has_many(Top::mids, Mid::new())
            .save();
        let top = new.on(&db).await.unwrap();
        let stored = Top::find(top.id).on(&db).await.unwrap();
        assert_eq!((stored.lock_version, top.lock_version), (1, 1));
    }
}

#[tokio::test]
async fn a_new_child_moves_the_parent_it_is_given_once() {
    for db in worlds("own_pr_given").await {
        let mid = Mid::find(1).on(&db).await.unwrap();
        let graph = Graph::create(Low::new()).belongs_to(Low::mid, Graph::of(&mid));
        let low = graph.save_saved().on(&db).await.unwrap();
        assert_eq!(state(&db).await, (1, 2, 1));
        let mid = low.parent(Low::mid).unwrap();
        assert_eq!((mid.lows_count, mid.lock_version), (2, 1));
    }
}

/// In a transaction of the caller's: the record is current there too.
#[tokio::test]
async fn a_graph_saved_in_a_transaction_hands_back_the_lock_version() {
    for db in worlds("own_pr_tx").await {
        db.transaction(async |tx| {
            let top = Top::find(1).on(tx).await?;
            let graph = Graph::of(&top).has_many(Top::mids, Mid::new());
            let top = graph.save().on(tx).await?;
            let stored = Top::find(1).on(tx).await?;
            assert_eq!(stored.lock_version, top.lock_version);
            top.touch().on(tx).await?;
            Ok::<_, loco_orm::Error>(())
        })
        .await
        .unwrap();
    }
}

/// One new record under two owners is one row with both keys, whichever owner saves it first.
#[tokio::test]
async fn a_shared_child_takes_the_key_of_each_owner() {
    for db in worlds("own_pr_shared").await {
        for first in [true, false] {
            let leaf = Shared::new(Leaf::new());
            let mid = Graph::create(Mid::new()).has_many(Mid::leaves, leaf.clone());
            let top = Graph::create(Top::new());
            let top = if first {
                top.has_many(Top::leaves, leaf)
                    .has_many(Top::mids, mid)
                    .save()
                    .on(&db)
                    .await
            } else {
                top.has_many(Top::mids, mid)
                    .has_many(Top::leaves, leaf)
                    .save()
                    .on(&db)
                    .await
            };
            let top = top.unwrap();
            let leaf = Leaf::query()
                .order(Leaf::id.desc())
                .first()
                .on(&db)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(leaf.top_id, Some(top.id));
            let mid = Mid::query()
                .order(Mid::id.desc())
                .first()
                .on(&db)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(leaf.mid_id, Some(mid.id));
        }
    }
}

/// A new record that is left unsaved because one attached to it is invalid leaves no row at all.
#[tokio::test]
async fn an_invalid_branch_writes_none_of_its_rows() {
    for db in worlds("own_pr_branch").await {
        let leaf = || Graph::create(Leaf::new()).has_many(Leaf::notes, Note::new());
        let note = Note::new().set(Note::text, "a");
        let note = Graph::create(note)
            .belongs_to(Note::leaf, leaf())
            .save()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(note.leaf_id, None);
        assert_eq!(count(&db, "pr_leaves").await, 0);
        Graph::create(Mid::new())
            .has_one(Mid::leaf, leaf())
            .save()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            (count(&db, "pr_leaves").await, count(&db, "pr_mids").await),
            (0, 2)
        );
    }
}

/// `save(validate: false)` leaves out the rules of the owner; a new record of a relation without `autosave` keeps its own.
#[tokio::test]
async fn skipping_validation_still_checks_a_new_child() {
    for db in worlds("own_pr_skip").await {
        let leaf = Graph::create(Leaf::new())
            .has_many(Leaf::notes, Note::new())
            .skip_validation();
        let refused = leaf.save().on(&db).await;
        assert!(matches!(refused, Err(loco_orm::Error::Validation(_))));
        assert_eq!(
            count(&db, "pr_leaves").await + count(&db, "pr_notes").await,
            0
        );
        // The record itself can say so.
        let note = Graph::create(Note::new()).skip_validation();
        Graph::create(Leaf::new())
            .has_many(Leaf::notes, note)
            .skip_validation()
            .save()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(count(&db, "pr_notes").await, 1);
        // Under `autosave` the owner's word counts.
        let loose = Graph::create(Leaf::new())
            .has_many(Leaf::own_notes, Note::new())
            .skip_validation();
        loose.save().on(&db).await.unwrap();
        assert_eq!(count(&db, "pr_notes").await, 2);
    }
}

/// A touch waits for the end of the transaction. A savepoint that touches or deletes the same parent and is rolled back
/// leaves it waiting.
#[tokio::test]
async fn a_rolled_back_savepoint_leaves_the_touch_of_the_transaction() {
    for db in worlds("own_pr_savepoint").await {
        for inner in ["touch", "delete", "own", "nested"] {
            run(&db, "UPDATE pr_tops SET lock_version = 0").await;
            let tx = db.begin().await.unwrap();
            let mid = || {
                Mid::new()
                    .set(Mid::top_id, Id::new(1))
                    .set(Mid::lows_count, 0)
            };
            mid().create().on(&tx).await.unwrap();
            let savepoint = tx.begin_savepoint().await.unwrap();
            match inner {
                "touch" => drop(mid().create().on(&savepoint).await.unwrap()),
                "delete" => Top::find(1)
                    .on(&savepoint)
                    .await
                    .unwrap()
                    .destroy()
                    .on(&savepoint)
                    .await
                    .unwrap(),
                "own" => drop(
                    Top::find(1)
                        .on(&savepoint)
                        .await
                        .unwrap()
                        .touch()
                        .on(&savepoint)
                        .await
                        .unwrap(),
                ),
                _ => {
                    let deeper = savepoint.begin_savepoint().await.unwrap();
                    mid().create().on(&deeper).await.unwrap();
                    deeper.commit().await.unwrap();
                }
            }
            savepoint.rollback().await.unwrap();
            tx.commit().await.unwrap();
            assert_eq!(state(&db).await.0, 1, "{inner}");
        }
        // Nothing waits after a savepoint that made the only touch.
        run(&db, "UPDATE pr_tops SET lock_version = 0").await;
        let tx = db.begin().await.unwrap();
        let savepoint = tx.begin_savepoint().await.unwrap();
        let mid = Mid::new()
            .set(Mid::top_id, Id::new(1))
            .set(Mid::lows_count, 0);
        mid.create().on(&savepoint).await.unwrap();
        savepoint.rollback().await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(state(&db).await.0, 0);
    }
}

/// A child written before its `after_save` or `after_destroy` failed is in the caller's transaction, and so is the touch
/// of its parents.
#[tokio::test]
async fn a_failed_after_callback_leaves_the_touch_with_the_row() {
    for db in worlds("own_pr_after").await {
        for op in ["create", "update", "destroy"] {
            for sql in [
                "UPDATE pr_tops SET lock_version = 0",
                "UPDATE pr_mids SET lock_version = 0, top_id = NULL",
                "DELETE FROM pr_leaves",
                "INSERT INTO pr_leaves (id, top_id, mid_id) VALUES (70, 1, 1)",
            ] {
                run(&db, sql).await;
            }
            let tx = db.begin().await.unwrap();
            let stored = Loud::find(70).on(&tx).await.unwrap();
            let (failed, rows) = match op {
                "create" => (
                    Loud::new()
                        .set(Loud::top_id, Id::new(1))
                        .set(Loud::mid_id, Id::new(1))
                        .create()
                        .on(&tx)
                        .await
                        .map(drop),
                    2,
                ),
                "update" => (
                    stored
                        .change()
                        .set(Loud::top_id, None)
                        .update()
                        .on(&tx)
                        .await
                        .map(drop),
                    1,
                ),
                _ => (stored.destroy().on(&tx).await, 0),
            };
            assert!(
                matches!(failed, Err(Error::Aborted { .. })),
                "{op}: {failed:?}"
            );
            tx.commit().await.unwrap();
            assert_eq!(Loud::count().on(&db).await.unwrap(), rows, "{op}");
            let (top, _, mid) = state(&db).await;
            assert_eq!((top, mid), (1, 1), "{op}");
        }
    }
}

/// A parent with a `touch` parent of its own is touched by each write, but its lock version moves once in a
/// transaction, as by Rails' one `UPDATE` at the commit.
#[tokio::test]
async fn a_transaction_moves_the_lock_version_of_a_touched_parent_once() {
    for db in worlds("own_pr_once").await {
        for sql in [
            "INSERT INTO pr_leaves (top_id, mid_id) VALUES (NULL, 1)",
            "INSERT INTO pr_leaves (top_id, mid_id) VALUES (NULL, 1)",
            "INSERT INTO pr_leaves (top_id, mid_id) VALUES (NULL, 1)",
        ] {
            run(&db, sql).await;
        }
        let new = || Quiet::new().set(Quiet::mid_id, Id::new(1));
        let tx = db.begin().await.unwrap();
        for leaf in Quiet::all().on(&tx).await.unwrap() {
            leaf.destroy().on(&tx).await.unwrap();
        }
        tx.commit().await.unwrap();
        assert_eq!(state(&db).await, (1, 1, 1));

        // Each transaction counts for itself.
        new().create().on(&db).await.unwrap();
        new().create().on(&db).await.unwrap();
        assert_eq!(state(&db).await, (3, 1, 3));

        // A savepoint that is rolled back takes its move with it.
        let tx = db.begin().await.unwrap();
        let point = tx.begin_savepoint().await.unwrap();
        new().create().on(&point).await.unwrap();
        point.rollback().await.unwrap();
        new().create().on(&tx).await.unwrap();
        new().create().on(&tx).await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(state(&db).await, (4, 1, 4));
    }
}

/// In the transaction of a test, each transaction of the code under test counts for itself.
#[tokio::test]
async fn a_block_in_the_transaction_of_a_test_moves_the_lock_version_again() {
    for db in worlds("own_pr_fixture").await {
        let tx = db.begin().await.unwrap();
        tx.__fixture();
        for version in 1..4 {
            let point = tx.begin_savepoint().await.unwrap();
            for _ in 0..2 {
                let new = Quiet::new().set(Quiet::mid_id, Id::new(1));
                new.create().on(&point).await.unwrap();
            }
            point.commit().await.unwrap();
            let mid = Mid::find(1).on(&tx).await.unwrap();
            assert_eq!(mid.lock_version, version);
        }
        tx.rollback().await.unwrap();
    }
}
