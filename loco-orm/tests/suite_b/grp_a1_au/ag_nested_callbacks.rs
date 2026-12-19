//! Association callbacks on nested entries (unit AG, D392): `before_add` / `after_add` run for
//! each new entry of a nested relation, in order, an `Err` aborts the whole save, and an
//! update or a destroy entry fires neither. Runs against SQLite always and Postgres when
//! `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Graph, Member, Owner};

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn note(event: &str, member: Member<'_, NbItem>) -> String {
    let name = match member {
        Member::New(values) => values.get(NbItem::name).unwrap_or_default(),
        Member::Stored(item) => item.name.clone(),
    };
    format!("{event} {name}")
}

fn before(_: Owner<'_, NbOwner>, member: Member<'_, NbItem>) -> Result<()> {
    let line = note("before", member);
    let veto = line.ends_with("veto");
    LOG.with(|log| log.borrow_mut().push(line));
    if veto {
        return Err(Error::aborted::<NbOwner>(Op::Create));
    }
    Ok(())
}

fn after(_: Owner<'_, NbOwner>, member: Member<'_, NbItem>) -> Result<()> {
    let line = note("after", member);
    let veto = line.ends_with("late");
    LOG.with(|log| log.borrow_mut().push(line));
    if veto {
        return Err(Error::aborted::<NbOwner>(Op::Create));
    }
    Ok(())
}

fn take_log() -> Vec<String> {
    LOG.with(|log| std::mem::take(&mut *log.borrow_mut()))
}

#[model(table_name = "ag_nb_owners")]
#[has_many(
    items: NbItem,
    foreign_key = owner_id,
    nested(allow_destroy),
    before_add = before,
    after_add = after
)]
pub struct NbOwner {
    pub id: Id<NbOwner>,
}

#[model(table_name = "ag_nb_items", params)]
#[belongs_to(owner: NbOwner, foreign_key = owner_id)]
pub struct NbItem {
    pub id: Id<NbItem>,
    pub owner_id: Option<Id<NbOwner>>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE ag_nb_owners (id INTEGER PRIMARY KEY AUTOINCREMENT)",
    "CREATE TABLE ag_nb_items (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER, name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS ag_nb_items",
    "DROP TABLE IF EXISTS ag_nb_owners",
    "CREATE TABLE ag_nb_owners (id bigserial PRIMARY KEY)",
    "CREATE TABLE ag_nb_items (id bigserial PRIMARY KEY, owner_id bigint, name text NOT NULL)",
];

fn params(json: &str) -> Vec<NbItemParams> {
    serde_json::from_str(json).unwrap()
}

async fn nested_callbacks(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    take_log();
    let owner = NbOwner::new().create().on(db).await?;

    // New entries: before_add then after_add, entry by entry, in the order given.
    Graph::of(&owner)
        .nested(NbOwner::items, params(r#"[{"name": "a"}, {"name": "b"}]"#))
        .save()
        .on(db)
        .await?;
    assert_eq!(take_log(), ["before a", "after a", "before b", "after b"]);
    assert_eq!(NbItem::query().count().on(db).await?, 2);

    // An update and a destroy entry fire neither callback.
    let items = NbItem::query().order(NbItem::id).all().on(db).await?;
    let json = format!(
        r#"[{{"id": {}, "name": "renamed"}}, {{"id": {}, "_destroy": true}}]"#,
        items[0].id.get(),
        items[1].id.get()
    );
    Graph::of(&owner)
        .nested(NbOwner::items, params(&json))
        .save()
        .on(db)
        .await?;
    assert_eq!(take_log(), Vec::<String>::new());
    assert_eq!(NbItem::query().count().on(db).await?, 1);

    // An Err from before_add aborts the save: the entry before the veto is rolled back too.
    let err = Graph::of(&owner)
        .nested(
            NbOwner::items,
            params(r#"[{"name": "c"}, {"name": "veto"}]"#),
        )
        .save()
        .on(db)
        .await;
    assert!(err.is_err());
    assert_eq!(take_log(), ["before c", "after c", "before veto"]);
    assert_eq!(NbItem::query().count().on(db).await?, 1);

    // So does an Err from after_add.
    let err = Graph::of(&owner)
        .nested(NbOwner::items, params(r#"[{"name": "late"}]"#))
        .save()
        .on(db)
        .await;
    assert!(err.is_err());
    assert_eq!(take_log(), ["before late", "after late"]);
    assert_eq!(NbItem::query().count().on(db).await?, 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    nested_callbacks(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ag_nested_callbacks: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    nested_callbacks(&db, &POSTGRES_DDL).await
}
