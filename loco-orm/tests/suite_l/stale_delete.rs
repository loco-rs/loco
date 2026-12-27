//! Deleting a record of a `#[lock_version]` model that somebody else wrote since it was read
//! (Rails 8.1 `locking/optimistic.rb`): `delete` leaves the row and says nothing, `destroy` is
//! `Error::Stale`, a collection's `delete` goes by key alone, a `has_one` by the held version.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::query_assertions::capture_queries;
use loco_orm::{raw, Dialect};

#[model(table_name = "sd_owners")]
#[has_one(one: Kid, dependent = delete_all)]
#[has_many(kids: Kid, dependent = delete_all, counter_cache = kids_count)]
#[has_many(dkids: Kid, dependent = delete)]
pub struct Owner {
    pub id: Id<Owner>,
    #[column(default)]
    pub kids_count: i64,
    #[lock_version]
    pub lock_version: i32,
}

#[model(table_name = "sd_kids")]
#[belongs_to(owner: Owner, counter_cache = kids_count)]
pub struct Kid {
    pub id: Id<Kid>,
    pub n: i32,
    #[lock_version]
    pub lock_version: Option<i32>,
}

#[model(table_name = "sd_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub n: i32,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    #[lock_version]
    pub lock_version: i32,
}

/// A kid of `owner`, held as it was before somebody else wrote it.
async fn stale(owner: &Owner, db: &Db) -> Kid {
    let kid = Kid::new()
        .set(Kid::owner_id, owner.id)
        .set(Kid::n, 1)
        .create()
        .on(db)
        .await
        .unwrap();
    let other = Kid::find(kid.id).on(db).await.unwrap();
    other.change().set(Kid::n, 2).update().on(db).await.unwrap();
    kid
}

async fn left(id: Id<Kid>, db: &Db) -> bool {
    Kid::filter(Kid::id.eq(id)).exists().on(db).await.unwrap()
}

async fn count(owner: &Owner, db: &Db) -> i64 {
    Owner::find(owner.id).on(db).await.unwrap().kids_count
}

#[tokio::test]
async fn a_stale_record_is_not_deleted() {
    let mut all = vec![sqlite().await];
    all.extend(pg("stale_delete").await);
    for db in &all {
        let lite = db.dialect() == Dialect::Sqlite;
        let (pk, time) = if lite {
            ("INTEGER PRIMARY KEY", "TEXT")
        } else {
            ("bigserial PRIMARY KEY", "timestamptz")
        };
        for ddl in [
            format!("CREATE TABLE sd_owners (id {pk}, kids_count bigint NOT NULL DEFAULT 0, lock_version integer NOT NULL DEFAULT 0)"),
            format!("CREATE TABLE sd_kids (id {pk}, owner_id bigint NOT NULL, n integer NOT NULL, lock_version integer)"),
            format!("CREATE TABLE sd_notes (id {pk}, n integer NOT NULL, deleted_at {time}, lock_version integer NOT NULL DEFAULT 0)"),
        ] {
            raw::execute(&ddl).run().on(db).await.unwrap();
        }
        let owner = Owner::new().create().on(db).await.unwrap();

        // `record.delete`: one statement that names the version; the row stays, no error.
        let kid = stale(&owner, db).await;
        let id = kid.id;
        let (done, sent) = capture_queries(kid.delete()).on(db).await;
        done.unwrap();
        assert_eq!(sent.queries.len(), 1);
        assert!(
            sent.queries[0].contains(r#""sd_kids"."lock_version" = "#),
            "{}",
            sent.queries[0]
        );
        assert!(left(id, db).await);
        assert_eq!(count(&owner, db).await, 1);
        // Read again, it goes; a row that is gone is no error either. No counter moves.
        let fresh = Kid::find(id).on(db).await.unwrap();
        fresh.clone().delete().on(db).await.unwrap();
        assert!(!left(id, db).await);
        fresh.delete().on(db).await.unwrap();
        assert_eq!(count(&owner, db).await, 1);

        // A version of NULL is matched as NULL.
        let kid = stale(&owner, db).await;
        raw::execute("UPDATE sd_kids SET lock_version = NULL")
            .run()
            .on(db)
            .await
            .unwrap();
        let null = Kid::find(kid.id).on(db).await.unwrap();
        assert_eq!(null.lock_version, None);
        null.delete().on(db).await.unwrap();
        assert!(!left(kid.id, db).await);

        // `destroy`, by itself and through a collection: stale, and nothing moved.
        let before = count(&owner, db).await;
        let kid = stale(&owner, db).await;
        let id = kid.id;
        assert!(matches!(
            kid.clone().destroy().on(db).await,
            Err(Error::Stale { .. })
        ));
        let held = Owner::find(owner.id).on(db).await.unwrap();
        assert!(matches!(
            held.assoc(Owner::dkids).destroy(&kid).on(db).await,
            Err(Error::Stale { .. })
        ));
        assert!(left(id, db).await);
        assert_eq!(count(&owner, db).await, before + 1);

        // A `dependent = delete_all` collection deletes by key, and counts it.
        let held = Owner::find(owner.id).on(db).await.unwrap();
        held.assoc(Owner::kids).delete(&kid).on(db).await.unwrap();
        assert!(!left(id, db).await);
        assert_eq!(count(&owner, db).await, before);

        // `owner.one = nil` over a held target that is stale: the row stays (Rails `target.delete`).
        let owner = Owner::new().create().on(db).await.unwrap();
        let kid = stale(&owner, db).await;
        let held = Owner::find(owner.id).on(db).await.unwrap();
        held.assoc(Owner::one)
            .clear_over(Some(&kid))
            .on(db)
            .await
            .unwrap();
        assert!(left(kid.id, db).await);
        assert_eq!(count(&owner, db).await, 1);

        // An owner with dependents is checked before they go, and nobody may write it after.
        let stale_owner = Owner::find(owner.id).on(db).await.unwrap();
        Owner::filter(Owner::id.eq(owner.id))
            .change()
            .set(Owner::kids_count, 1)
            .update_all()
            .on(db)
            .await
            .unwrap();
        let (gone, sent) = capture_queries(stale_owner.destroy()).on(db).await;
        assert!(matches!(gone, Err(Error::Stale { .. })), "{gone:?}");
        assert!(left(kid.id, db).await);
        let check = sent
            .queries
            .iter()
            .find(|s| s.contains("lock_version"))
            .unwrap();
        assert_eq!(check.contains("FOR UPDATE"), !lite, "{check}");

        // A soft delete marks the row under the same check, and moves the version.
        let note = Note::new().set(Note::n, 1).create().on(db).await.unwrap();
        let old = note.clone();
        let note = note.change().set(Note::n, 2).update().on(db).await.unwrap();
        old.delete().on(db).await.unwrap();
        assert_eq!(Note::count().on(db).await.unwrap(), 1);
        note.delete().on(db).await.unwrap();
        assert_eq!(Note::count().on(db).await.unwrap(), 0);
        let marked = Note::query()
            .with_deleted()
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(marked.lock_version, 2);
    }
}
