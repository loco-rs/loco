//! `Select::size`, `is_empty` and `many` (unit R5, D181): Rails' `size`, `empty?` and `many?`
//! on a relation that carries a `select(..)`. Behaviour (the SQL of each statement is compared by the conformance ports) on SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §84 is `guide_select_state`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "r5_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
    pub kind: String,
}

/// Keyed on a string, so `create_or_find_by` has a unique index to collide with.
#[model(table_name = "r5_subs")]
pub struct Sub {
    #[primary_key]
    pub nick: String,
    pub note: Option<String>,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE r5_things (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, kind TEXT NOT NULL)",
    "CREATE TABLE r5_subs (nick TEXT PRIMARY KEY, note TEXT)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS r5_things",
    "DROP TABLE IF EXISTS r5_subs",
    "CREATE TABLE r5_things (id bigserial PRIMARY KEY, name text NOT NULL, kind text NOT NULL)",
    "CREATE TABLE r5_subs (nick text PRIMARY KEY, note text)",
];

/// Rails `Sub.where(nick: "alice").create_or_find_by(nick: "bob")` when `bob` exists: the read
/// back is `rewhere(nick: "bob")`, so the scope's own `nick` condition does not hide the row.
async fn guide_create_or_find_by_scope(db: &Db) -> Result<()> {
    Sub::new().set(Sub::nick, "bob").create().on(db).await?;
    let scoped = Sub::query().filter(Sub::nick.eq("alice"));
    let (found, created) = scoped
        .create_or_find_by(Sub::nick.eq("bob"), Sub::new())
        .on(db)
        .await?;
    assert_eq!(found.nick, "bob");
    assert!(!created);
    Ok(())
}

/// Rails `Thing.select(:name, :kind)` followed by `size`, `empty?` and `many?`.
async fn guide_select_state(db: &Db) -> Result<()> {
    let names = || Thing::query().select((Thing::name, Thing::kind));
    assert_eq!(names().size().on(db).await?, 3);
    assert!(!names().is_empty().on(db).await?);
    assert!(names().many().on(db).await?);
    // A distinct select counts the distinct rows.
    assert_eq!(
        Thing::query()
            .distinct()
            .select(Thing::kind)
            .size()
            .on(db)
            .await?,
        2
    );
    assert!(
        !Thing::query()
            .limit(1)
            .select(Thing::name)
            .many()
            .on(db)
            .await?
    );
    assert!(
        Thing::query()
            .limit(0)
            .select(Thing::name)
            .is_empty()
            .on(db)
            .await?
    );
    Ok(())
}

/// Rails `Thing.from(Thing.all.distinct, Thing.quoted_table_name).select(:name).order(:name)`.
async fn guide_from_query(db: &Db) -> Result<()> {
    let direct = Thing::query().select(Thing::name).order(Thing::name.asc());
    let derived = Thing::query()
        .from_query(Thing::query().distinct())
        .select(Thing::name)
        .order(Thing::name.asc());
    let sql = derived.to_sql_with_binds(db.dialect())?.0;
    assert!(sql.contains("FROM (SELECT DISTINCT"), "{sql}");
    assert_eq!(derived.all().on(db).await?, direct.all().on(db).await?);
    // The conditions of the outer query read the derived table by the model's name.
    let tea = Thing::query()
        .from_query(Thing::query().filter(Thing::kind.eq("drink")))
        .filter(Thing::name.eq("Tea"));
    assert_eq!(tea.count().on(db).await?, 1);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (name, kind) in [("Tea", "drink"), ("Coffee", "drink"), ("Mug", "ware")] {
        Thing::new()
            .set(Thing::name, name)
            .set(Thing::kind, kind)
            .create()
            .on(db)
            .await?;
    }
    guide_select_state(db).await?;
    guide_from_query(db).await?;
    guide_create_or_find_by_scope(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("r5_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE r5_things").run().on(&db).await?;
    raw::execute("DROP TABLE r5_subs").run().on(&db).await?;
    Ok(())
}
