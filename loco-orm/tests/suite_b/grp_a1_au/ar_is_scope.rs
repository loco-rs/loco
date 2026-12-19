//! `Compare::is(Option<_>)` and `Query::scope(fn)` (D1320): a value that may be absent is
//! `= ?` or `IS NULL`; a scope function reads left to right. SQLite always, Postgres when
//! `ORM_PG_URL` is set. Guide `querying.md` §3.1 and §15.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "ais_people")]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
    pub title: Option<String>,
}

impl Person {
    fn by_name(q: Query<Person>) -> Query<Person> {
        q.order(Person::name)
    }
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Person::new()
        .set(Person::name, "Ann")
        .set(Person::title, Some("Dr.".to_owned()))
        .create()
        .on(db)
        .await?;
    Person::new()
        .set(Person::name, "Bob")
        .set(Person::title, None)
        .create()
        .on(db)
        .await?;
    Person::new()
        .set(Person::name, "Cy")
        .set(Person::title, Some("Mr.".to_owned()))
        .create()
        .on(db)
        .await?;

    let wanted: Option<String> = None;
    let none = Person::filter(Person::title.is(wanted.as_deref()))
        .all()
        .on(db)
        .await?;
    assert_eq!(none.len(), 1);
    assert_eq!(none[0].name, "Bob");
    let wanted = Some("Dr.".to_owned());
    let some = Person::filter(Person::title.is(wanted.as_deref()))
        .all()
        .on(db)
        .await?;
    assert_eq!(some.len(), 1);
    assert_eq!(some[0].name, "Ann");

    let sql = Person::filter(Person::title.is(None::<&str>)).to_sql(Dialect::Sqlite)?;
    assert!(sql.contains("IS NULL"), "{sql}");

    let names: Vec<String> = Person::query()
        .filter(Person::title.is_not_null())
        .scope(Person::by_name)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, ["Ann", "Cy"]);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &["CREATE TABLE ais_people (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, title TEXT)"],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_is_scope: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS ais_people",
            "CREATE TABLE ais_people (id bigserial PRIMARY KEY, name text NOT NULL, title text)",
        ],
    )
    .await?;
    raw::execute("DROP TABLE ais_people").run().on(&db).await?;
    Ok(())
}
