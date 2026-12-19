//! Bulk-write features of unit I3 (D186): `record_timestamps` on bulk writes and on the model,
//! `greatest` / `least`, `has_many` proxy `insert_all` / `upsert_all`, and
//! `Query::create_with(..).insert_all`. SQL snapshots and behaviour on SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §88 is `guide_88`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{greatest, least};
use loco_orm::write::Graph;
use loco_orm::Dialect;

#[model(table_name = "i3_owners")]
#[has_many(parts: Part, foreign_key = owner_id)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table_name = "i3_parts")]
pub struct Part {
    pub id: Id<Part, i32>,
    pub owner_id: Option<Id<Owner>>,
    pub code: String,
    pub kind: Option<String>,
    #[column(default)]
    pub rank: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

/// `Model.record_timestamps = false`.
#[model(table_name = "i3_parts", record_timestamps = false)]
pub struct QuietPart {
    pub id: Id<QuietPart, i32>,
    pub code: String,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

/// Two `belongs_to` of one model, and a polymorphic reference.
#[model(table_name = "i3_deals")]
#[belongs_to(billing: Owner, foreign_key = billing_id)]
#[belongs_to(shipping: Owner, foreign_key = shipping_id)]
pub struct Deal {
    pub id: Id<Deal>,
    pub billing_id: Option<Id<Owner>>,
    pub shipping_id: Option<Id<Owner>>,
}

#[model(table_name = "i3_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Owner)]
    pub subject: NoteSubject,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE i3_deals (id INTEGER PRIMARY KEY AUTOINCREMENT, billing_id INTEGER, shipping_id INTEGER)",
    "CREATE TABLE i3_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, subject_type TEXT NOT NULL, subject_id INTEGER NOT NULL)",
    "CREATE TABLE i3_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE i3_parts (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER, \
     code TEXT NOT NULL UNIQUE, kind TEXT, rank INTEGER NOT NULL DEFAULT 0, created_at TEXT, updated_at TEXT)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS i3_notes",
    "DROP TABLE IF EXISTS i3_deals",
    "DROP TABLE IF EXISTS i3_parts",
    "DROP TABLE IF EXISTS i3_owners",
    "CREATE TABLE i3_deals (id bigserial PRIMARY KEY, billing_id bigint, shipping_id bigint)",
    "CREATE TABLE i3_notes (id bigserial PRIMARY KEY, subject_type text NOT NULL, subject_id bigint NOT NULL)",
    "CREATE TABLE i3_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE i3_parts (id serial PRIMARY KEY, owner_id bigint, code text NOT NULL UNIQUE, \
     kind text, rank integer NOT NULL DEFAULT 0, created_at timestamp, updated_at timestamp)",
];

type Log = Arc<Mutex<Vec<String>>>;

fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
    log
}

/// The one `INSERT` the log holds, then empties the log.
fn insert_sql(log: &Log) -> String {
    let seen = std::mem::take(&mut *log.lock().unwrap());
    let mut inserts = seen.into_iter().filter(|s| s.starts_with("INSERT"));
    let sql = inserts.next().expect("an insert");
    assert!(inserts.next().is_none(), "one insert");
    sql
}

/// `Part.insert_all!` with and without `record_timestamps:`, and a model that does not record.
async fn record_timestamps(db: &Db, log: &Log) -> Result<()> {
    Part::insert_all([Part::new().set(Part::code, "a")])
        .run()
        .on(db)
        .await?;
    let sql = insert_sql(log);
    assert!(
        sql.contains(r#""created_at""#) && sql.contains(r#""updated_at""#),
        "{sql}"
    );
    Part::insert_all([Part::new().set(Part::code, "b")])
        .record_timestamps(false)
        .run()
        .on(db)
        .await?;
    let sql = insert_sql(log);
    assert!(
        !sql.contains("created_at") && !sql.contains("updated_at"),
        "{sql}"
    );
    QuietPart::insert_all([QuietPart::new().set(QuietPart::code, "c")])
        .run()
        .on(db)
        .await?;
    let sql = insert_sql(log);
    assert!(!sql.contains("created_at"), "{sql}");
    QuietPart::insert_all([QuietPart::new().set(QuietPart::code, "d")])
        .record_timestamps(true)
        .run()
        .on(db)
        .await?;
    let sql = insert_sql(log);
    assert!(
        sql.contains(r#""created_at""#) && sql.contains(r#""updated_at""#),
        "{sql}"
    );
    // The rows read back as the SQL says.
    let stamped = |code: &str| Part::query().filter(Part::code.eq(code)).sole().on(db);
    assert!(stamped("a").await?.created_at.is_some());
    assert!(stamped("b").await?.created_at.is_none());
    assert!(stamped("c").await?.updated_at.is_none());
    assert!(stamped("d").await?.updated_at.is_some());
    // A model that does not record leaves `updated_at` alone on an update too.
    let quiet = QuietPart::query()
        .filter(QuietPart::code.eq("c"))
        .sole()
        .on(db)
        .await?;
    quiet
        .change()
        .set(QuietPart::code, "c2")
        .update()
        .on(db)
        .await?;
    let sql = std::mem::take(&mut *log.lock().unwrap());
    let update = sql
        .iter()
        .find(|s| s.starts_with("UPDATE"))
        .expect("an update");
    let set = update.split(" RETURNING").next().unwrap();
    assert!(!set.contains("updated_at"), "{update}");
    assert!(stamped("c2").await?.updated_at.is_none());
    // An upsert that does not record moves no `updated_at` either.
    let before = stamped("a").await?;
    Part::upsert(Part::new().set(Part::code, "a").set(Part::kind, "x"))
        .record_timestamps(false)
        .on_conflict(Part::code)
        .update_all_columns()
        .run()
        .on(db)
        .await?;
    let sql = insert_sql(log);
    assert!(!sql.contains("updated_at"), "{sql}");
    assert_eq!(stamped("a").await?.updated_at, before.updated_at);
    Ok(())
}

/// `on_duplicate: Arel.sql("rank = MAX(rank, 1)")` is `greatest`; `least` likewise.
async fn greatest_and_least(db: &Db, log: &Log) -> Result<()> {
    Part::insert_all([Part::new().set(Part::code, "g").set(Part::rank, 5)])
        .run()
        .on(db)
        .await?;
    log.lock().unwrap().clear();
    let on_g = |rank, code| {
        Part::upsert(Part::new().set(Part::code, code).set(Part::rank, rank))
            .on_conflict(Part::code)
    };
    on_g(1, "g")
        .set(Part::rank, greatest(Part::rank, 1))
        .run()
        .on(db)
        .await?;
    let sql = insert_sql(log);
    let function = if db.dialect() == Dialect::Sqlite {
        "MAX("
    } else {
        "GREATEST("
    };
    assert!(sql.contains(function), "{sql}");
    assert_eq!(
        Part::query()
            .filter(Part::code.eq("g"))
            .sole()
            .on(db)
            .await?
            .rank,
        Some(5)
    );
    on_g(1, "g")
        .set(Part::rank, least(Part::rank, 3))
        .run()
        .on(db)
        .await?;
    let sql = insert_sql(log);
    let function = if db.dialect() == Dialect::Sqlite {
        "MIN("
    } else {
        "LEAST("
    };
    assert!(sql.contains(function), "{sql}");
    assert_eq!(
        Part::query()
            .filter(Part::code.eq("g"))
            .sole()
            .on(db)
            .await?
            .rank,
        Some(3)
    );
    Ok(())
}

/// `owner.parts.insert_all!(rows)`, and `Part.create_with(kind: "X").insert_all!(rows)`.
async fn guide_88(db: &Db, log: &Log) -> Result<()> {
    let owner = Owner::new()
        .set(Owner::name, "Jimmy")
        .create()
        .on(db)
        .await?;
    let other = Owner::new().set(Owner::name, "Bob").create().on(db).await?;
    log.lock().unwrap().clear();
    // The owner's key wins over the one the row names.
    owner
        .assoc(Owner::parts)
        .insert_all([
            Part::new()
                .set(Part::code, "o1")
                .set(Part::owner_id, other.id),
            Part::new().set(Part::code, "o2"),
        ])
        .run()
        .on(db)
        .await?;
    let sql = insert_sql(log);
    assert!(sql.contains(r#""owner_id""#), "{sql}");
    assert_eq!(owner.related(Owner::parts).count().on(db).await?, 2);
    assert_eq!(other.related(Owner::parts).count().on(db).await?, 0);
    owner
        .assoc(Owner::parts)
        .upsert_all([Part::new().set(Part::code, "o3")])
        .on_conflict(Part::code)
        .update_all_columns()
        .run()
        .on(db)
        .await?;
    assert_eq!(owner.related(Owner::parts).count().on(db).await?, 3);
    log.lock().unwrap().clear();
    Part::query()
        .create_with(Part::new().set(Part::kind, "X"))
        .insert_all([
            Part::new().set(Part::code, "x1"),
            Part::new().set(Part::code, "x2").set(Part::kind, "Y"),
        ])
        .run()
        .on(db)
        .await?;
    let kinds = Part::query()
        .filter(Part::code.in_list(["x1", "x2"]))
        .order(Part::code.asc())
        .select(Part::kind)
        .all()
        .on(db)
        .await?;
    assert_eq!(kinds, vec![Some("X".to_owned()), Some("Y".to_owned())]);
    Part::query()
        .create_with(Part::new().set(Part::kind, "Z"))
        .upsert_all([Part::new().set(Part::code, "x3")])
        .on_conflict(Part::code)
        .update_all_columns()
        .run()
        .on(db)
        .await?;
    assert_eq!(
        Part::query()
            .filter(Part::code.eq("x3"))
            .sole()
            .on(db)
            .await?
            .kind,
        Some("Z".to_owned())
    );
    Ok(())
}

/// `deal.billing = deal.shipping = Owner.new` saves one owner; a polymorphic parent is saved
/// first and its kind and key are the field's columns.
async fn graph_parents(db: &Db, log: &Log) -> Result<()> {
    let owners = Owner::query().count().on(db).await?;
    let deal = Graph::create(Deal::new())
        .belongs_to_both(
            Deal::billing,
            Deal::shipping,
            Owner::new().set(Owner::name, "Shared"),
        )
        .save()
        .on(db)
        .await?;
    assert_eq!(Owner::query().count().on(db).await? - owners, 1);
    assert!(deal.billing_id.is_some());
    assert_eq!(deal.billing_id, deal.shipping_id);
    log.lock().unwrap().clear();
    let note = Graph::create(Note::new())
        .belongs_to_morph(Note::subject, Owner::new().set(Owner::name, "Subject"))
        .save()
        .on(db)
        .await?;
    assert_eq!(Owner::query().count().on(db).await? - owners, 2);
    let sql = insert_sql_of(log, "i3_notes");
    assert!(
        sql.contains(r#""subject_type""#) && sql.contains(r#""subject_id""#),
        "{sql}"
    );
    let owner = Owner::query()
        .filter(Owner::name.eq("Subject"))
        .sole()
        .on(db)
        .await?;
    assert!(matches!(note.subject, NoteSubject::Owner(id) if id == owner.id));
    Ok(())
}

/// The `INSERT` into `table` the log holds.
fn insert_sql_of(log: &Log, table: &str) -> String {
    let seen = std::mem::take(&mut *log.lock().unwrap());
    seen.into_iter()
        .find(|s| s.starts_with("INSERT") && s.contains(table))
        .expect("an insert")
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let log = record(db);
    record_timestamps(db, &log).await?;
    greatest_and_least(db, &log).await?;
    guide_88(db, &log).await?;
    graph_parents(db, &log).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("i3_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE i3_notes",
        "DROP TABLE i3_deals",
        "DROP TABLE i3_parts",
        "DROP TABLE i3_owners",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
