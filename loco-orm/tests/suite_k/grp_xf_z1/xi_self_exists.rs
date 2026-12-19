//! `exists` / `missing` / `any` over a relation whose target is the owner's own table (D1841,
//! GAPS-PP `self-join-alias`): Rails `Member.where.missing(:apprentices)` reads the target as
//! `members apprentices_members`; here the correlated subquery reads it as `<table>_1`, so the
//! outer row keeps the table's own name. SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xi_people")]
#[belongs_to(boss: Person, foreign_key = boss_id)]
#[has_many(reports: Person, foreign_key = boss_id)]
pub struct Person {
    pub id: Id<Person>,
    pub boss_id: Option<Id<Person>>,
    pub name: String,
    pub level: i32,
}

async fn names(q: Query<Person>, db: &Db) -> Vec<String> {
    // The ordering column is selected too: PostgreSQL rejects `SELECT DISTINCT` with an `ORDER BY` outside the select
    // list, as Rails sends it (D2513).
    let rows: Vec<(String, Id<Person>)> = q
        .order(Person::id)
        .select((Person::name, Person::id))
        .all()
        .on(db)
        .await
        .unwrap();
    rows.into_iter().map(|(name, _)| name).collect()
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    let ann = Person::new()
        .set(Person::name, "Ann")
        .set(Person::level, 3)
        .create()
        .on(db)
        .await?;
    let bob = Person::new()
        .set(Person::name, "Bob")
        .set(Person::level, 2)
        .set(Person::boss_id, ann.id)
        .create()
        .on(db)
        .await?;
    Person::new()
        .set(Person::name, "Cy")
        .set(Person::level, 1)
        .set(Person::boss_id, bob.id)
        .create()
        .on(db)
        .await?;
    Person::new()
        .set(Person::name, "Di")
        .set(Person::level, 1)
        .set(Person::boss_id, ann.id)
        .create()
        .on(db)
        .await?;
    Person::new()
        .set(Person::name, "Ed")
        .set(Person::level, 1)
        .create()
        .on(db)
        .await?;

    // Rails `Person.where.associated(:reports)` joins: a boss with two reports is two rows, `.distinct` makes it one (D1891).
    assert_eq!(
        names(Person::filter(Person::reports.exists()), db).await,
        ["Ann", "Ann", "Bob"]
    );
    assert_eq!(
        names(Person::filter(Person::reports.exists()).distinct(), db).await,
        ["Ann", "Bob"]
    );
    // Rails `Person.where.missing(:reports)`.
    assert_eq!(
        names(Person::filter(Person::reports.missing()), db).await,
        ["Cy", "Di", "Ed"]
    );
    // A condition on the target: bosses of a level-1 report.
    assert_eq!(
        names(Person::filter(Person::reports.any(Person::level.eq(1))), db).await,
        ["Ann", "Bob"]
    );
    assert_eq!(
        names(
            Person::filter(Person::reports.any(Person::name.eq("Cy"))),
            db
        )
        .await,
        ["Bob"]
    );
    // The upward side: people whose boss row exists.
    assert_eq!(
        names(Person::filter(Person::boss.exists()), db).await,
        ["Bob", "Cy", "Di"]
    );
    assert_eq!(
        names(Person::filter(Person::boss.missing()), db).await,
        ["Ann", "Ed"]
    );
    // Combined with a filter on the outer row, which must stay the outer row.
    assert_eq!(
        names(
            Person::filter(Person::reports.exists())
                .filter(Person::level.eq(3))
                .distinct(),
            db
        )
        .await,
        ["Ann"]
    );
    let sql = seen.lock().unwrap().join("\n");
    assert!(
        sql.contains("xi_people_1"),
        "the target is read under an alias: {sql}"
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &["CREATE TABLE xi_people (id INTEGER PRIMARY KEY AUTOINCREMENT, boss_id INTEGER, name TEXT NOT NULL, level INTEGER NOT NULL)"],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_self_exists: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_people",
            "CREATE TABLE xi_people (id bigserial PRIMARY KEY, boss_id bigint, name text NOT NULL, level integer NOT NULL)",
        ],
    )
    .await?;
    raw::execute("DROP TABLE xi_people").run().on(&db).await?;
    Ok(())
}
