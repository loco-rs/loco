//! The destroy of a record with a lock version and dependents, as in Rails 8.1: a direct dependent leaves the owner's
//! counter alone, so the owner goes; one below it counts the owner down, which moves the version, and the owner is stale.
use std::sync::Mutex;

use loco_orm::query_assertions::capture_queries;
use loco_orm::{prelude::*, Callbacks, Chain};

use super::*;

static SAID: Mutex<Vec<&str>> = Mutex::new(Vec::new());

#[model(table_name = "ns_shelves", callbacks)]
#[has_many(boxes: Crate, foreign_key = shelf_id, dependent = delete)]
#[has_many(lent: Crate, foreign_key = owner_id, dependent = delete)]
#[has_many(labels: Label, as = on, dependent = delete)]
pub struct Shelf {
    pub id: Id<Shelf>,
    #[column(default)]
    pub boxes_count: i64,
    #[lock_version]
    pub lock_version: i64,
}

impl Callbacks for Shelf {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_commit(|_, _| {
                SAID.lock().unwrap().push("commit");
            })
            .after_rollback(|_, _| {
                SAID.lock().unwrap().push("rollback");
            });
    }
}

#[model(table_name = "ns_crates")]
#[belongs_to(shelf: Shelf, optional, counter_cache = boxes_count)]
#[belongs_to(parent: Crate, optional)]
#[has_many(children: Crate, foreign_key = parent_id, dependent = delete)]
pub struct Crate {
    pub id: Id<Crate>,
    pub shelf_id: Option<Id<Shelf>>,
    pub owner_id: Option<Id<Shelf>>,
    pub parent_id: Option<Id<Crate>>,
}

#[model(table_name = "ns_labels")]
pub struct Label {
    pub id: Id<Label>,
    #[polymorphic(Shelf, counter_cache = boxes_count)]
    pub on: Option<LabelOn>,
}

/// The same rows under an owner that is only marked.
#[model(table_name = "ns_shelves")]
#[has_many(slips: Slip, foreign_key = shelf_id, counter_cache = boxes_count, dependent = delete)]
pub struct Kept {
    pub id: Id<Kept>,
    #[column(default)]
    pub boxes_count: i64,
    #[lock_version]
    pub lock_version: i64,
    #[soft_delete]
    pub gone_at: Option<Timestamp>,
}

#[model(table_name = "ns_slips")]
#[belongs_to(shelf: Kept, counter_cache = boxes_count)]
pub struct Slip {
    pub id: Id<Slip>,
    #[soft_delete]
    pub gone_at: Option<Timestamp>,
}

async fn shelf(db: &Db) -> Shelf {
    Shelf::new().create().on(db).await.unwrap()
}

async fn held(
    shelf: Option<Id<Shelf>>,
    owner: Option<Id<Shelf>>,
    parent: Option<Id<Crate>>,
    db: &Db,
) -> Id<Crate> {
    Crate::new()
        .set(Crate::shelf_id, shelf)
        .set(Crate::owner_id, owner)
        .set(Crate::parent_id, parent)
        .create()
        .on(db)
        .await
        .unwrap()
        .id
}

/// Reads the shelf again and destroys it: what came back, what was sent and what is left.
async fn gone(id: Id<Shelf>, db: &Db) -> (Result<(), Error>, Vec<String>, (i64, i64)) {
    let shelf = Shelf::find(id).on(db).await.unwrap();
    SAID.lock().unwrap().clear();
    let (done, sent) = capture_queries(shelf.destroy()).on(db).await;
    let left = (
        Shelf::count().on(db).await.unwrap(),
        Crate::count().on(db).await.unwrap(),
    );
    (done.map(|_| ()), sent.queries, left)
}

#[tokio::test]
async fn an_owner_whose_version_a_dependent_below_moved_is_stale() {
    for options in targets("ns_nested").await {
        let db = Db::connect_with(options).await.unwrap();
        let (key, time) = match db.dialect() {
            Dialect::Postgres => ("bigserial PRIMARY KEY", "timestamptz"),
            _ => ("INTEGER PRIMARY KEY", "text"),
        };
        for sql in [
            format!("CREATE TABLE ns_shelves (id {key}, boxes_count bigint NOT NULL DEFAULT 0, lock_version bigint NOT NULL DEFAULT 0, gone_at {time})"),
            format!("CREATE TABLE ns_crates (id {key}, shelf_id bigint, owner_id bigint, parent_id bigint)"),
            format!("CREATE TABLE ns_labels (id {key}, on_type text, on_id bigint)"),
            format!("CREATE TABLE ns_slips (id {key}, shelf_id bigint NOT NULL, gone_at {time})"),
        ] {
            run(&db, &sql).await;
        }

        // Direct dependents: the count is not sent, and the `DELETE` names the version.
        let id = shelf(&db).await.id;
        held(Some(id), None, None, &db).await;
        held(Some(id), None, None, &db).await;
        Label::new()
            .set(Label::on, Some(LabelOn::Shelf(id)))
            .create()
            .on(&db)
            .await
            .unwrap();
        let (done, sent, left) = gone(id, &db).await;
        done.unwrap();
        assert_eq!(left, (0, 0));
        assert_eq!(Label::count().on(&db).await.unwrap(), 0);
        assert!(!sent.iter().any(|s| s.contains("UPDATE")), "{sent:?}");
        let last = sent.iter().rfind(|s| s.starts_with("DELETE")).unwrap();
        assert!(last.contains("lock_version"), "{last}");
        assert_eq!(*SAID.lock().unwrap(), ["commit"]);

        // A box in a box on the same shelf: nothing goes, and the shelf's own callbacks do not run.
        let id = shelf(&db).await.id;
        let outer = held(Some(id), None, None, &db).await;
        held(Some(id), None, Some(outer), &db).await;
        let (done, _, left) = gone(id, &db).await;
        assert!(matches!(done, Err(Error::Stale { .. })), "{done:?}");
        assert_eq!(left, (1, 2));
        assert_eq!(Shelf::find(id).on(&db).await.unwrap().boxes_count, 2);
        assert!(SAID.lock().unwrap().is_empty());

        // The inner box on no shelf moves nothing.
        run(
            &db,
            "UPDATE ns_crates SET shelf_id = NULL WHERE parent_id IS NOT NULL",
        )
        .await;
        let (done, _, left) = gone(id, &db).await;
        done.unwrap();
        assert_eq!(left, (0, 0));

        // A dependent by another key than the one that is counted.
        let id = shelf(&db).await.id;
        held(Some(id), Some(id), None, &db).await;
        run(&db, "UPDATE ns_crates SET shelf_id = owner_id").await;
        let other = shelf(&db).await.id;
        held(Some(other), Some(id), None, &db).await;
        let (done, _, left) = gone(id, &db).await;
        done.unwrap();
        assert_eq!(left, (1, 0));
        assert_eq!(Shelf::find(other).on(&db).await.unwrap().boxes_count, 0);
        run(&db, "DELETE FROM ns_shelves").await;

        // An owner that is only marked stays, and its count follows.
        let kept = Kept::new().create().on(&db).await.unwrap();
        for _ in 0..2 {
            Slip::new()
                .set(Slip::shelf_id, kept.id)
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let kept = Kept::find(kept.id).on(&db).await.unwrap();
        assert_eq!(kept.boxes_count, 2);
        let id = kept.id;
        kept.destroy().on(&db).await.unwrap();
        let marked = Kept::query().with_deleted().find(id).on(&db).await.unwrap();
        assert!(marked.gone_at.is_some());
        assert_eq!(marked.boxes_count, 0);
    }
}

/// PostgreSQL refuses an `UPDATE` that sets a column twice, which an explicit lock version, a
/// delta given again and a reset of a column that is added to would all do.
#[tokio::test]
async fn a_counter_named_twice_is_set_once() {
    for options in targets("ns_counters").await {
        let db = Db::connect_with(options).await.unwrap();
        let (key, time) = match db.dialect() {
            Dialect::Postgres => ("bigserial PRIMARY KEY", "timestamptz"),
            _ => ("INTEGER PRIMARY KEY", "text"),
        };
        for sql in [
            format!("CREATE TABLE ns_shelves (id {key}, boxes_count bigint NOT NULL DEFAULT 0, lock_version bigint NOT NULL DEFAULT 0, gone_at {time})"),
            format!("CREATE TABLE ns_slips (id {key}, shelf_id bigint NOT NULL, gone_at {time})"),
        ] {
            run(&db, &sql).await;
        }
        let id = Kept::new().create().on(&db).await.unwrap().id;
        for _ in 0..2 {
            Slip::new()
                .set(Slip::shelf_id, id)
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let stored = async || {
            let shelf = Kept::find(id).on(&db).await.unwrap();
            (shelf.boxes_count, shelf.lock_version)
        };

        // The lock version is added to itself: it moves by that, as in Rails.
        Kept::counters([id])
            .add(Kept::boxes_count, 4)
            .add(Kept::lock_version, 3)
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(stored().await, (6, 5));

        // A delta given again is added up.
        Kept::counters([id])
            .add(Kept::boxes_count, 1)
            .add(Kept::boxes_count, 2)
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(stored().await, (9, 6));
        let too_much = Kept::counters([id])
            .add(Kept::boxes_count, i64::MAX)
            .add(Kept::boxes_count, 1)
            .update()
            .on(&db)
            .await;
        assert!(
            matches!(too_much, Err(Error::Configuration(_))),
            "{too_much:?}"
        );
        assert_eq!(stored().await, (9, 6));

        // A reset takes the count, whatever is added.
        Kept::counters([id])
            .add(Kept::boxes_count, 5)
            .reset(Kept::slips)
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(stored().await, (2, 7));

        // `increment!` of the lock version moves it once.
        let shelf = Kept::find(id).on(&db).await.unwrap();
        shelf
            .increment_now(Kept::lock_version, 1)
            .on(&db)
            .await
            .unwrap();
        assert_eq!(stored().await, (2, 8));
    }
}

/// PostgreSQL keeps the types a statement was prepared with. The same text with values of other
/// types would end the connection, or read one number as another.
#[tokio::test]
async fn one_text_takes_values_of_other_types() {
    for options in targets("ns_types").await {
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TABLE ns_counts (id bigint, size bigint)").await;
        run(&db, "INSERT INTO ns_counts VALUES (1, 1), (2, 2), (3, 3)").await;
        // One connection for them all.
        db.transaction(async |tx| {
            let sql = "SELECT count(*) FROM ns_counts WHERE size > $1";
            for _ in 0..2 {
                let (n,): (i64,) = raw::query(sql).bind(1_i64).one().on(tx).await?;
                assert_eq!(n, 2);
                let (n,): (i64,) = raw::query(sql).bind(2_i32).one().on(tx).await?;
                assert_eq!(n, 1);
                let (n,): (i64,) = raw::query(sql).bind(0.5_f64).one().on(tx).await?;
                assert_eq!(n, 3);
                let (n,): (i64,) = raw::query(sql).bind(1_i16).one().on(tx).await?;
                assert_eq!(n, 2);
            }
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
    }
}
