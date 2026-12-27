//! Deprecated associations, `Scoped` and the typed transaction and explain
//! events. SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §66 is `guide_section_66`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::exec::ExplainPayload;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use loco_orm::{
    AssociationUse, DeprecatedAssociations, DeprecationMode, ExplainRegistry, TransactionEvent,
    TransactionKind, TransactionOutcome, UseContext,
};

#[model(table_name = "z1_shops")]
#[has_many(items: Item)]
#[has_many(old_items: Item, foreign_key = shop_id, deprecated)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "z1_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

/// A model with a default scope, for `Scoped::unscoped`.
#[model(table_name = "z1_notes", default_scope = live)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
    pub archived: bool,
}

fn live(q: Query<Note>) -> Query<Note> {
    q.filter(Note::archived.eq(false))
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE z1_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE z1_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES z1_shops(id), name TEXT NOT NULL)",
    "CREATE TABLE z1_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, archived BOOLEAN NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS z1_notes",
    "DROP TABLE IF EXISTS z1_items",
    "DROP TABLE IF EXISTS z1_shops",
    "CREATE TABLE z1_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE z1_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES z1_shops(id), name text NOT NULL)",
    "CREATE TABLE z1_notes (id bigserial PRIMARY KEY, title text NOT NULL, archived boolean NOT NULL)",
];

fn both<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    })
}

#[allow(
    clippy::tuple_array_conversions,
    reason = "the joined results are gathered into an array to iterate them"
)]
#[test]
fn a_deprecated_relation_joins_like_any_other() {
    // `deprecated` changes what a use reports, never the statement.
    let [s, p] = both(|d| {
        Shop::query()
            .joins(Shop::old_items)
            .select(Shop::id)
            .to_sql(d)
    });
    let [s2, p2] = both(|d| Shop::query().joins(Shop::items).select(Shop::id).to_sql(d));
    assert_eq!(
        s,
        r#"SELECT "z1_shops"."id" FROM "z1_shops" INNER JOIN "z1_items" ON "z1_items"."shop_id" = "z1_shops"."id""#
    );
    assert_eq!((s, p), (s2, p2));
}

#[test]
fn explainable_statements() {
    assert!(loco_orm::exec::explainable("  /* c */ select 1"));
    assert!(loco_orm::exec::explainable(
        "WITH s AS (VALUES (3)) SELECT 1 FROM s"
    ));
    assert!(!loco_orm::exec::explainable("select_db yo"));
    assert!(!loco_orm::exec::explainable("SHOW max_identifier_length"));
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<Shop> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
    for name in ["Tea", "Coffee"] {
        Item::new()
            .set(Item::shop_id, north.id)
            .set(Item::name, name)
            .create()
            .on(db)
            .await?;
    }
    Ok(north)
}

type Events = Arc<Mutex<Vec<TransactionEvent>>>;

/// The transaction events: nothing is reported until a statement runs, a nested block that
/// restarts an unwritten parent shares its event, and the outcome is reported at the end.
async fn transactions(db: &Db, north: &Shop) -> Result<()> {
    let events = Events::default();
    let sink = Arc::clone(&events);
    db.on_transaction(move |e| sink.lock().unwrap().push(*e));
    db.transaction::<_, _, loco_orm::Error>(async |_tx| Ok(()))
        .await?;
    assert!(
        events.lock().unwrap().is_empty(),
        "an empty block reports nothing"
    );

    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        Shop::find(north.id).on(tx).await?;
        Ok(())
    })
    .await?;
    let seen = std::mem::take(&mut *events.lock().unwrap());
    assert!(matches!(
        seen[..],
        [
            TransactionEvent::Started {
                kind: TransactionKind::Real,
                ..
            },
            TransactionEvent::Finished {
                outcome: TransactionOutcome::Commit,
                ..
            }
        ]
    ));

    // A rolled back savepoint of a parent that had written nothing restarts the parent.
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        tx.transaction::<_, _, loco_orm::Error>(async |sp| {
            Item::new()
                .set(Item::shop_id, north.id)
                .set(Item::name, "Mug")
                .create()
                .on(sp)
                .await?;
            sp.set_rollback_only();
            Ok(())
        })
        .await?;
        tx.set_rollback_only();
        Ok(())
    })
    .await?;
    let outcomes: Vec<TransactionOutcome> = events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            TransactionEvent::Finished { outcome, .. } => Some(*outcome),
            TransactionEvent::Started { .. } => None,
        })
        .collect();
    assert_eq!(
        outcomes[outcomes.len() - 2..],
        [TransactionOutcome::Restart, TransactionOutcome::Rollback]
    );
    Ok(())
}

async fn explain(db: &Db, north: &Shop) -> Result<()> {
    let registry = Arc::new(ExplainRegistry::new());
    db.collect_explainable(&registry);
    Shop::find(north.id).on(db).await?;
    assert!(
        registry.queries().is_empty(),
        "not collecting until started"
    );
    registry.set_collect(true);
    Shop::find(north.id).on(db).await?;
    let queries = registry.queries();
    assert_eq!(queries.len(), 1);
    assert!(queries[0].0.contains("z1_shops"));
    registry.finish(&ExplainPayload {
        name: Some("SCHEMA"),
        sql: "select 1",
        binds: &[],
        failed: false,
    });
    assert_eq!(registry.queries().len(), 1, "SCHEMA statements are ignored");
    Ok(())
}

async fn deprecations(db: &Db, north: &Shop) -> Result<()> {
    let seen: Arc<Mutex<Vec<AssociationUse>>> = Arc::default();
    let sink = Arc::clone(&seen);
    db.on_deprecated_association(move |u, _| sink.lock().unwrap().push(*u));
    db.set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Notify));
    north.related(Shop::items).all().on(db).await?;
    assert!(seen.lock().unwrap().is_empty());
    let line = line!();
    north.related(Shop::old_items).all().on(db).await?;
    Shop::query().joins(Shop::old_items).count().on(db).await?;
    Shop::query().includes(Shop::old_items).all().on(db).await?;
    let used = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(
        used.iter().map(|u| u.context).collect::<Vec<_>>(),
        [
            UseContext::Method(loco_orm::MethodKind::Read),
            UseContext::Join,
            UseContext::Preload
        ]
    );
    assert_eq!(
        used[0].message(),
        format!(
            "The association Shop#old_items is deprecated, the method old_items was invoked ({}:{})",
            file!(),
            line + 1
        )
    );
    // Each names the line that ran it.
    let lines: Vec<_> = used
        .iter()
        .map(|u| u.location.map(|at| (at.file(), at.line())))
        .collect();
    assert_eq!(lines, [1, 2, 3].map(|n| Some((file!(), line + n))));

    db.set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Raise));
    let raised = north.related(Shop::old_items).all().on(db).await;
    assert!(matches!(raised, Err(Error::DeprecatedAssociation(_))));
    db.set_deprecated_associations(DeprecatedAssociations::default());
    Ok(())
}

/// `Shop.where(name: "North").scoping { .. }` as a value.
async fn guide_section_66(db: &Db) -> Result<()> {
    let scope = Shop::filter(Shop::name.eq("North")).scoping();
    assert_eq!(scope.all().count().on(db).await?, 1);
    // Nested: the inner `limit` wins and conditions add up.
    let nested = scope.scoping(Shop::query().limit(1));
    assert_eq!(nested.all().all().on(db).await?.len(), 1);
    // `Shop.unscoped { .. }` leaves the outer scope out; the outer value is untouched.
    assert_eq!(scope.unscoped().count().on(db).await?, 1);
    assert_eq!(scope.all().count().on(db).await?, 1);
    // `unscoped` also drops the model's default scope, as `Model.unscoped` does.
    Note::new()
        .set(Note::title, "live")
        .set(Note::archived, false)
        .create()
        .on(db)
        .await?;
    Note::new()
        .set(Note::title, "gone")
        .set(Note::archived, true)
        .create()
        .on(db)
        .await?;
    let notes = Note::query().scoping();
    assert_eq!(notes.all().count().on(db).await?, 1);
    assert_eq!(notes.unscoped().count().on(db).await?, 2);
    Ok(())
}

/// A bulk write through a deprecated association reports it too.
async fn bulk_deprecations(db: &Db, north: &Shop) -> Result<()> {
    db.set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Raise));
    let deleted = north.related(Shop::old_items).delete_all().on(db).await;
    assert!(matches!(deleted, Err(Error::DeprecatedAssociation(_))));
    let updated = north
        .related(Shop::old_items)
        .change()
        .set(Item::name, "x")
        .update_all()
        .on(db)
        .await;
    assert!(matches!(updated, Err(Error::DeprecatedAssociation(_))));
    db.set_deprecated_associations(DeprecatedAssociations::default());
    assert_eq!(
        Item::query().count().on(db).await?,
        2,
        "nothing was written"
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    let north = seed(db, ddl).await?;
    transactions(db, &north).await?;
    explain(db, &north).await?;
    deprecations(db, &north).await?;
    bulk_deprecations(db, &north).await?;
    guide_section_66(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("z1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
