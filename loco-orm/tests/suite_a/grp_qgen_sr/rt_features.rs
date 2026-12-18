//! Unit RT (D199): `Query::build`, `build_many`, `first_or_initialize` and
//! `find_or_initialize_by`: the unsaved row a relation starts (Rails `relation.new` /
//! `first_or_initialize`). SQLite always, Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §101 is `guide_build_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "rt_birds")]
pub struct Bird {
    pub id: Id<Bird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub color: Option<String>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE rt_birds (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, color TEXT)"];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS rt_birds",
    "CREATE TABLE rt_birds (id bigserial PRIMARY KEY, name text, color text)",
];

fn green() -> Query<Bird> {
    Bird::query().filter(Bird::color.eq("green"))
}

/// `Bird.where(color: "green").new([{ name: "parrot" }, { name: "canary" }])`: unsaved rows
/// that carry the relation's conditions.
async fn guide_build_page(db: &Db) -> Result<()> {
    let birds = green().build_many([
        Bird::new().set(Bird::name, "parrot"),
        Bird::new().set(Bird::name, "canary"),
    ]);
    assert_eq!(
        birds.iter().map(|b| b.get(Bird::name)).collect::<Vec<_>>(),
        [Some("parrot".to_owned()), Some("canary".to_owned())]
    );
    assert_eq!(
        birds.iter().map(|b| b.get(Bird::color)).collect::<Vec<_>>(),
        [Some("green".to_owned()), Some("green".to_owned())]
    );
    // Nothing was written.
    assert_eq!(Bird::query().count().on(db).await?, 0);
    let saved = birds.into_iter().next().unwrap().create().on(db).await?;
    assert_eq!(saved.name.as_deref(), Some("parrot"));
    assert_eq!(Bird::query().count().on(db).await?, 1);
    Ok(())
}

/// `Bird.where(color: "green").having(id: 1).group(:id)`: whole records over a grouping that
/// covers the key.
async fn guide_records_page(db: &Db) -> Result<()> {
    let parrot = Bird::new()
        .set(Bird::name, "parrot")
        .set(Bird::color, "green")
        .create().on(db)
        .await?;
    Bird::new()
        .set(Bird::name, "canary")
        .set(Bird::color, "yellow")
        .create().on(db)
        .await?;
    let grouped = Bird::filter(Bird::color.eq("green"))
        .having(Bird::id.eq(parrot.id))
        .group(Bird::id)
        .records()
        .all().on(db)
        .await?;
    assert_eq!(grouped, [parrot]);
    Ok(())
}

/// Rails' `find_or_create_by` reads first and inserts through `create_or_find_by`: a row that
/// appears between the two is read back, not an error.
async fn guide_find_or_create_page(db: &Db) -> Result<()> {
    let (made, created) = Bird::query()
        .find_or_create_by(
            Bird::name.eq("wren"),
            Bird::new().set(Bird::color, "brown"),
        ).on(db)
        .await?;
    assert!(created);
    let (found, created) = Bird::query()
        .find_or_create_by(
            Bird::name.eq("wren"),
            Bird::new().set(Bird::color, "grey"),
        ).on(db)
        .await?;
    assert!(!created);
    assert_eq!(found, made);
    assert_eq!(found.color.as_deref(), Some("brown"));
    Ok(())
}

#[test]
fn grouped_records_sql() {
    for (dialect, sql) in [
        (
            Dialect::Sqlite,
            r#"SELECT "rt_birds"."id", "rt_birds"."name", "rt_birds"."color" FROM "rt_birds" WHERE "rt_birds"."color" = ? GROUP BY "rt_birds"."id" HAVING "rt_birds"."id" = ?"#,
        ),
        (
            Dialect::Postgres,
            r#"SELECT "rt_birds"."id", "rt_birds"."name", "rt_birds"."color" FROM "rt_birds" WHERE "rt_birds"."color" = $1 GROUP BY "rt_birds"."id" HAVING "rt_birds"."id" = $2"#,
        ),
    ] {
        let text = Bird::filter(Bird::color.eq("green"))
            .having(Bird::id.eq(Id::new(1)))
            .group(Bird::id)
            .records()
            .to_sql(dialect)
            .unwrap();
        assert_eq!(text, sql);
    }
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_build_page(db).await?;
    raw::execute("DELETE FROM rt_birds").run().on(db).await?;
    guide_records_page(db).await?;
    guide_find_or_create_page(db).await?;
    raw::execute("DELETE FROM rt_birds").run().on(db).await?;

    // `first_or_initialize` finds nothing: an unsaved row over the scope, validated by
    // the model's rules, and not written.
    let parrot = green()
        .first_or_initialize(Bird::new().set(Bird::name, "parrot")).on(db)
        .await?;
    assert!(parrot.new_record());
    parrot.validate().unwrap();
    assert_eq!(parrot.get(Bird::name), Some("parrot".to_owned()));
    assert_eq!(parrot.get(Bird::color), Some("green".to_owned()));
    // No name: the presence rule fails.
    let blank = green().first_or_initialize(Bird::new()).on(db).await?;
    assert!(blank.new_record());
    blank.validate().unwrap_err();
    assert_eq!(blank.get(Bird::color), Some("green".to_owned()));
    assert_eq!(Bird::query().count().on(db).await?, 0);

    // `find_or_initialize_by`: new, then saved, then found.
    let bob = Bird::query()
        .find_or_initialize_by(
            Bird::name.eq("bob"),
            Bird::new().set(Bird::color, "blue"),
        ).on(db)
        .await?;
    assert!(bob.new_record());
    assert_eq!(bob.get(Bird::name), Some("bob".to_owned()));
    assert_eq!(bob.get(Bird::color), Some("blue".to_owned()));
    let OrNew::New(built) = bob else {
        panic!("a new row")
    };
    let saved = built.create().on(db).await?;
    let again = Bird::query()
        .find_or_initialize_by(Bird::name.eq("bob"), Bird::new()).on(db)
        .await?;
    assert!(!again.new_record());
    assert_eq!(again.get(Bird::color), Some("blue".to_owned()));
    let OrNew::Found(found) = again else {
        panic!("a found row")
    };
    assert_eq!(found, saved);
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
        eprintln!("rt_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE rt_birds").run().on(&db).await?;
    Ok(())
}
