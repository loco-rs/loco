//! Persistence: several managed timestamps per role and `Date`
//! stamps on an upsert, `no_touch`, `returning_keys`, a key handed to a create by a hook,
//! and a schema-qualified table. SQL snapshots for both dialects; the behaviour runs
//! against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §43 is `guide_timestamps`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use chrono::NaiveDate;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

/// Two `updated` stamps (a datetime and a date) and one `created`.
#[model(table_name = "p1_gadgets")]
pub struct Gadget {
    pub id: Id<Gadget, i32>,
    pub name: String,
    pub stock: i32,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<Date>,
}

/// The key comes from `before_create`, not from the database.
#[model(table_name = "p1_numbered", callbacks)]
pub struct Numbered {
    pub id: Id<Numbered, i32>,
    pub label: String,
}

impl Callbacks for Numbered {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        new.set(Self::id, Id::<Self, i32>::new(4242));
        Ok(())
    }
}

/// A table in the `public` schema, named with it.
#[model(table_name = "public.p1_ledgers")]
pub struct Ledger {
    pub id: Id<Ledger, i32>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE p1_gadgets (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
     stock INTEGER NOT NULL, created_at TEXT, updated_at TEXT, updated_on TEXT)",
    "CREATE TABLE p1_numbered (id INTEGER PRIMARY KEY, label TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS p1_gadgets",
    "DROP TABLE IF EXISTS p1_numbered",
    "DROP TABLE IF EXISTS public.p1_ledgers",
    "CREATE TABLE p1_gadgets (id serial PRIMARY KEY, name text NOT NULL, stock integer NOT NULL, \
     created_at timestamp, updated_at timestamp, updated_on date)",
    "CREATE TABLE p1_numbered (id integer PRIMARY KEY, label text NOT NULL)",
    "CREATE TABLE public.p1_ledgers (id serial PRIMARY KEY, name text NOT NULL)",
];

fn day(y: i32, m: u32, d: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .and_then(|date| date.and_hms_opt(8, 0, 0))
        .expect("a date")
}

/// The statements `run` sends, from the statement hook.
async fn statements<F, Fut, T>(db: &Db, run: F) -> Result<(T, Vec<String>)>
where
    F: FnOnce() -> Fut,
    Fut: std::future::IntoFuture<Output = Result<T>>,
{
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    let out = run().await?;
    let sql = seen.lock().unwrap().clone();
    Ok((out, sql))
}

// -- snapshots ---------------------------------------------------------------------

#[test]
fn schema_qualified_table_is_quoted_per_part() {
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let select = Ledger::query()
            .filter(Ledger::name.eq("x"))
            .to_sql(dialect)
            .unwrap();
        assert!(
            select.contains(r#"FROM "public"."p1_ledgers" WHERE "public"."p1_ledgers"."name""#),
            "{dialect:?}: {select}"
        );
    }
}

// -- behaviour ----------------------------------------------------------------------

/// `Gadget.upsert_all`: `created_at` only on insert, every `updated` stamp only when a
/// written value changes.
async fn guide_timestamps(db: &Db) -> Result<()> {
    let old = day(2016, 1, 1);
    Gadget::new()
        .set(Gadget::name, "lamp")
        .set(Gadget::stock, 1)
        .set(Gadget::created_at, old)
        .set(Gadget::updated_at, old)
        .create()
        .on(db)
        .await?;
    let gadget = Gadget::query().sole().on(db).await?;
    let upsert = |stock: i32| {
        Gadget::upsert(
            Gadget::new()
                .set(Gadget::id, gadget.id)
                .set(Gadget::name, "lamp")
                .set(Gadget::stock, stock),
        )
        .on_conflict(Gadget::id)
        .update_all_columns()
    };
    // Nothing changes: nothing is stamped.
    upsert(1).run().on(db).await?;
    let same = Gadget::find(gadget.id).on(db).await?;
    assert_eq!(same.updated_at, Some(old));
    assert_eq!(same.created_at, Some(old));
    // A value changes: both `updated` stamps move, `created_at` stays.
    let (_, sql) = statements(db, || upsert(2).run().on(db)).await?;
    let text = sql.join("\n");
    let (_, update) = text.split_once("DO UPDATE").expect("an upsert");
    assert!(update.contains(r#""updated_on""#) && update.contains(r#""updated_at""#));
    assert!(!update.contains(r#""created_at""#), "{text}");
    let moved = Gadget::find(gadget.id).on(db).await?;
    assert_eq!(moved.created_at, Some(old));
    assert!(moved.updated_at > Some(old));
    assert!(moved.updated_on.is_some());
    Ok(())
}

/// `save(touch: false)`: the write leaves `updated_at` alone.
async fn no_touch_checks(db: &Db) -> Result<()> {
    let old = day(2016, 1, 1);
    let gadget = Gadget::new()
        .set(Gadget::name, "fan")
        .set(Gadget::stock, 1)
        .set(Gadget::created_at, old)
        .set(Gadget::updated_at, old)
        .set(Gadget::updated_on, old.date())
        .create()
        .on(db)
        .await?;
    let (quiet, sql) = statements(db, || {
        gadget
            .clone()
            .change()
            .set(Gadget::name, "fan v2")
            .no_touch()
            .update()
            .on(db)
    })
    .await?;
    assert_eq!(quiet.name, "fan v2");
    assert_eq!(quiet.updated_at, Some(old));
    assert_eq!(quiet.updated_on, Some(old.date()));
    let update = sql
        .iter()
        .find(|s| s.starts_with("UPDATE"))
        .expect("an update");
    let set = update.split(" WHERE").next().unwrap_or(update);
    assert!(
        !set.contains("updated_at") && !set.contains("updated_on"),
        "{update}"
    );
    // Without it the stamps move.
    let loud = quiet
        .change()
        .set(Gadget::name, "fan v3")
        .update()
        .on(db)
        .await?;
    assert!(loud.updated_at > Some(old));
    // A bulk write too (`update_all().no_touch()`).
    let rows = Gadget::filter(Gadget::id.eq(gadget.id))
        .change()
        .set(Gadget::stock, 9)
        .update_all()
        .on(db)
        .await?;
    assert_eq!(rows, 1);
    let after = Gadget::find(gadget.id).on(db).await?;
    assert_eq!(after.stock, 9);
    assert_eq!(after.updated_at, loud.updated_at);
    Ok(())
}

/// `insert_all` answers the keys, and only the keys.
async fn returning_keys_checks(db: &Db) -> Result<()> {
    let rows =
        ["a", "b", "c"].map(|name| Gadget::new().set(Gadget::name, name).set(Gadget::stock, 0));
    let (keys, sql) = statements(db, || {
        db.transaction(async |tx| Gadget::insert_all(rows).returning_keys().on(tx).await)
    })
    .await?;
    assert_eq!(keys.len(), 3);
    let insert = sql
        .iter()
        .find(|s| s.starts_with("INSERT"))
        .expect("an insert");
    assert!(insert.ends_with(r#"RETURNING "id""#), "{insert}");
    let names: Vec<String> = Gadget::find_many(keys)
        .on(db)
        .await?
        .into_iter()
        .map(|g| g.name)
        .collect();
    assert_eq!(names, ["a", "b", "c"]);
    Ok(())
}

/// A key a hook computes is the key the row is stored under.
async fn prefetched_key_checks(db: &Db) -> Result<()> {
    let row = Numbered::new()
        .set(Numbered::label, "x")
        .create()
        .on(db)
        .await?;
    assert_eq!(row.id, Id::<Numbered, i32>::new(4242));
    assert_eq!(Numbered::find(4242).on(db).await?.label, "x");
    Ok(())
}

/// Every statement of a model on `public.p1_ledgers` names the schema.
async fn schema_qualified_checks(db: &Db) -> Result<()> {
    let (ledger, sql) = statements(db, || {
        Ledger::new().set(Ledger::name, "main").create().on(db)
    })
    .await?;
    assert!(
        sql[0].starts_with(r#"INSERT INTO "public"."p1_ledgers""#),
        "{}",
        sql[0]
    );
    let renamed = ledger
        .change()
        .set(Ledger::name, "books")
        .update()
        .on(db)
        .await?;
    assert_eq!(Ledger::find(renamed.id).on(db).await?.name, "books");
    assert_eq!(Ledger::query().count().on(db).await?, 1);
    let (_, sql) = statements(db, || async { renamed.destroy().on(db).await.map(|()| 1) }).await?;
    assert!(
        sql.iter()
            .any(|s| s.starts_with(r#"DELETE FROM "public"."p1_ledgers""#)),
        "{sql:?}"
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str], schemas: bool) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_timestamps(db).await?;
    no_touch_checks(db).await?;
    returning_keys_checks(db).await?;
    prefetched_key_checks(db).await?;
    if schemas {
        schema_qualified_checks(db).await?;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL, false).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("p1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL, true).await?;
    for statement in [
        "DROP TABLE p1_gadgets",
        "DROP TABLE p1_numbered",
        "DROP TABLE public.p1_ledgers",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
