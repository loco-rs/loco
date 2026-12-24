//! Writes that change rows they have not read move those rows' `#[lock_version]` as Rails'
//! `update_all` does, so a stale copy is refused afterwards: `dependent = nullify`, `clear`, a
//! nullified join row, `cascade`, a soft `dependent = delete_all`, and a lock column holding NULL.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "blv_owners")]
#[has_many(tags: BlvTag, foreign_key = owner_id, dependent = nullify)]
#[has_many(joins: BlvJoin, foreign_key = owner_id)]
#[has_many(targets: BlvTarget, through = joins, source = target, dependent = nullify)]
#[has_one(badge: BlvBadge, foreign_key = owner_id, dependent = nullify)]
#[has_many(lines: BlvLine, foreign_key = owner_code, primary_key = code)]
pub struct BlvOwner {
    pub id: Id<BlvOwner>,
    pub code: String,
}

/// The owners as a model whose delete, and its dependents' with it, is soft.
#[model(table_name = "blv_owners")]
#[has_many(notes: BlvNote, foreign_key = owner_id, dependent = delete_all)]
pub struct BlvSoftOwner {
    pub id: Id<BlvSoftOwner>,
    pub code: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

#[model(table_name = "blv_tags")]
#[belongs_to(owner: BlvOwner, foreign_key = owner_id)]
pub struct BlvTag {
    pub id: Id<BlvTag>,
    pub owner_id: Option<Id<BlvOwner>>,
    pub name: String,
    #[lock_version]
    pub lock_version: i32,
}

#[model(table_name = "blv_badges")]
pub struct BlvBadge {
    pub id: Id<BlvBadge>,
    pub owner_id: Option<Id<BlvOwner>>,
    pub name: String,
    #[lock_version]
    pub lock_version: i32,
}

#[model(table_name = "blv_notes")]
pub struct BlvNote {
    pub id: Id<BlvNote>,
    pub owner_id: Id<BlvSoftOwner>,
    pub name: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    #[lock_version]
    pub lock_version: i64,
}

#[model(table_name = "blv_targets")]
pub struct BlvTarget {
    pub id: Id<BlvTarget>,
    pub name: String,
}

#[model(table_name = "blv_joins")]
#[belongs_to(target: BlvTarget, foreign_key = target_id)]
pub struct BlvJoin {
    pub id: Id<BlvJoin>,
    pub owner_id: Id<BlvOwner>,
    pub target_id: Option<Id<BlvTarget>>,
    pub name: String,
    #[lock_version]
    pub lock_version: i32,
}

#[model(table_name = "blv_lines")]
pub struct BlvLine {
    pub id: Id<BlvLine>,
    pub owner_code: String,
    pub name: String,
    #[lock_version]
    pub lock_version: Option<i32>,
}

async fn databases(name: &str) -> Vec<Db> {
    let mut all = vec![sqlite().await];
    all.extend(pg(name).await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY AUTOINCREMENT"
        } else {
            "bigserial PRIMARY KEY"
        };
        let stamp = if db.dialect() == Dialect::Sqlite {
            "TEXT"
        } else {
            "timestamptz"
        };
        for table in [
            "owners (id PK, code text NOT NULL, deleted_at STAMP)",
            "tags (id PK, owner_id bigint, name text NOT NULL, lock_version integer NOT NULL DEFAULT 0)",
            "badges (id PK, owner_id bigint, name text NOT NULL, lock_version integer NOT NULL DEFAULT 0)",
            "notes (id PK, owner_id bigint NOT NULL, name text NOT NULL, deleted_at STAMP, lock_version bigint NOT NULL DEFAULT 0)",
            "targets (id PK, name text NOT NULL)",
            "joins (id PK, owner_id bigint NOT NULL, target_id bigint, name text NOT NULL, lock_version integer NOT NULL DEFAULT 0)",
            "lines (id PK, owner_code text NOT NULL, name text NOT NULL, lock_version integer)",
        ] {
            let table = table.replace("PK", pk).replace("STAMP", stamp);
            raw::execute(&format!("CREATE TABLE blv_{table}"))
                .run()
                .on(db)
                .await
                .unwrap();
        }
    }
    all
}

async fn owner(db: &Db) -> BlvOwner {
    BlvOwner::new()
        .set(BlvOwner::code, "a")
        .create()
        .on(db)
        .await
        .unwrap()
}

async fn tag(db: &Db, owner: &BlvOwner) -> BlvTag {
    BlvTag::new()
        .set(BlvTag::owner_id, owner.id)
        .set(BlvTag::name, "old")
        .create()
        .on(db)
        .await
        .unwrap()
}

/// The stale copy's save is refused, and the row keeps what the bulk write left.
async fn refuses_stale_tag(db: &Db, stale: BlvTag) {
    let id = stale.id;
    let saved = stale
        .change()
        .set(BlvTag::name, "stale")
        .update()
        .on(db)
        .await;
    assert!(matches!(saved, Err(Error::Stale { .. })), "{saved:?}");
    let now = BlvTag::find(id).on(db).await.unwrap();
    assert_eq!((now.owner_id, now.name.as_str()), (None, "old"));
    assert_eq!(now.lock_version, 1);
}

#[tokio::test]
async fn deleting_the_owner_moves_a_nullified_childs_version() {
    for db in databases("blv_nullify").await {
        let owner = owner(&db).await;
        let stale = tag(&db, &owner).await;
        owner.destroy().on(&db).await.unwrap();
        refuses_stale_tag(&db, stale).await;
    }
}

#[tokio::test]
async fn clear_moves_a_nullified_childs_version() {
    for db in databases("blv_clear").await {
        let owner = owner(&db).await;
        let stale = tag(&db, &owner).await;
        owner.assoc(BlvOwner::tags).clear().on(&db).await.unwrap();
        refuses_stale_tag(&db, stale).await;
    }
}

/// Rails nullifies a `has_one` with `update_columns`, which leaves the version.
#[tokio::test]
async fn a_nullified_has_one_keeps_its_version() {
    for db in databases("blv_has_one").await {
        let owner = owner(&db).await;
        let badge = BlvBadge::new()
            .set(BlvBadge::owner_id, owner.id)
            .set(BlvBadge::name, "b")
            .create()
            .on(&db)
            .await
            .unwrap();
        owner.destroy().on(&db).await.unwrap();
        let now = BlvBadge::find(badge.id).on(&db).await.unwrap();
        assert_eq!((now.owner_id, now.lock_version), (None, 0));
    }
}

#[tokio::test]
async fn a_nullified_join_row_moves_its_version() {
    for db in databases("blv_through").await {
        for clear in [false, true] {
            let owner = owner(&db).await;
            let target = BlvTarget::new()
                .set(BlvTarget::name, "t")
                .create()
                .on(&db)
                .await
                .unwrap();
            let stale = BlvJoin::new()
                .set(BlvJoin::owner_id, owner.id)
                .set(BlvJoin::target_id, target.id)
                .set(BlvJoin::name, "old")
                .create()
                .on(&db)
                .await
                .unwrap();
            if clear {
                owner
                    .assoc(BlvOwner::targets)
                    .clear()
                    .on(&db)
                    .await
                    .unwrap();
            } else {
                owner.destroy().on(&db).await.unwrap();
            }
            let now = BlvJoin::find(stale.id).on(&db).await.unwrap();
            assert_eq!(
                (now.target_id, now.lock_version),
                (None, 1),
                "clear: {clear}"
            );
            let saved = stale
                .change()
                .set(BlvJoin::name, "stale")
                .update()
                .on(&db)
                .await;
            assert!(matches!(saved, Err(Error::Stale { .. })), "{saved:?}");
        }
    }
}

#[tokio::test]
async fn a_soft_dependent_delete_all_moves_the_version() {
    for db in databases("blv_soft").await {
        let owner = BlvSoftOwner::new()
            .set(BlvSoftOwner::code, "s")
            .create()
            .on(&db)
            .await
            .unwrap();
        let note = BlvNote::new()
            .set(BlvNote::owner_id, owner.id)
            .set(BlvNote::name, "n")
            .create()
            .on(&db)
            .await
            .unwrap();
        owner.destroy().on(&db).await.unwrap();
        let now = BlvNote::query()
            .with_deleted()
            .find(note.id)
            .on(&db)
            .await
            .unwrap();
        assert!(now.deleted_at.is_some());
        assert_eq!(now.lock_version, 1);
    }
}

/// `cascade` rewrites the children's link, and a NULL version counts as 0 (Rails' `COALESCE`).
#[tokio::test]
async fn a_null_version_counts_as_zero() {
    for db in databases("blv_null").await {
        let owner = owner(&db).await;
        let line = BlvLine::new()
            .set(BlvLine::owner_code, "a")
            .set(BlvLine::name, "l")
            .create()
            .on(&db)
            .await
            .unwrap();
        let version = async || BlvLine::find(line.id).on(&db).await.unwrap().lock_version;
        let forget = async || {
            raw::execute("UPDATE blv_lines SET lock_version = NULL")
                .run()
                .on(&db)
                .await
                .unwrap();
        };
        forget().await;
        owner
            .change()
            .set(BlvOwner::code, "b")
            .cascade(BlvOwner::lines)
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(version().await, Some(1));
        forget().await;
        BlvLine::filter(BlvLine::name.eq("l"))
            .change()
            .set(BlvLine::name, "m")
            .update_all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(version().await, Some(1));
    }
}
