//! Unit PK (D190): a `through` chain that visits one table twice reads it under an alias.
//! A join names the target by its own name and the earlier visits of the table by
//! `<table>_<n>`; `related`, `includes` and `exists` do the same inside the chain. SQL snapshots for
//! SQLite and Postgres; the behaviour runs against SQLite always and Postgres when `ORM_PG_URL`
//! is set. `docs/guide/querying.md` §92 is `guide_repeated_table_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

/// `has_many :reports, foreign_key: :manager_id` (people), `has_many :report_posts,
/// through: :reports, source: :posts` (people, then posts), `has_many :reports_of_reports`
/// (people, then people again).
#[model(table_name = "pk_people")]
#[has_many(reports: Person, foreign_key = manager_id)]
#[has_many(posts: Post, foreign_key = person_id)]
#[has_many(report_posts: Post, through = reports, source = posts)]
#[has_many(reports_of_reports: Person, through = reports, source = reports)]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
    pub manager_id: Option<Id<Person>>,
}

#[model(table_name = "pk_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub person_id: Id<Person>,
    pub title: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE pk_people (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
     manager_id INTEGER)",
    "CREATE TABLE pk_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, person_id INTEGER NOT NULL, \
     title TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS pk_posts",
    "DROP TABLE IF EXISTS pk_people",
    "CREATE TABLE pk_people (id bigserial PRIMARY KEY, name text NOT NULL, manager_id bigint)",
    "CREATE TABLE pk_posts (id bigserial PRIMARY KEY, person_id bigint NOT NULL, \
     title text NOT NULL)",
];

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    })
}

#[test]
fn a_repeated_table_is_aliased() {
    // `Person.joins(:report_posts)`: `pk_people` is the source and again a link of the chain.
    let [s, p] = sql(|d| {
        Person::query()
            .joins(Person::report_posts)
            .select(Person::id)
            .to_sql(d)
    });
    let expected = r#"SELECT "pk_people"."id" FROM "pk_people" INNER JOIN "pk_people" AS "pk_people_1" ON "pk_people_1"."manager_id" = "pk_people"."id" INNER JOIN "pk_posts" ON "pk_posts"."person_id" = "pk_people_1"."id""#;
    assert!(
        s == expected && p == expected,
        "sqlite:   {s}\npostgres: {p}"
    );
}

/// Boss 1 manages Mid 2, who manages Low 3; Mid wrote "mid post", Low "low post".
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let boss = Person::new()
        .set(Person::name, "Boss")
        .create()
        .on(db)
        .await?;
    let mid = Person::new()
        .set(Person::name, "Mid")
        .set(Person::manager_id, boss.id)
        .create()
        .on(db)
        .await?;
    let low = Person::new()
        .set(Person::name, "Low")
        .set(Person::manager_id, mid.id)
        .create()
        .on(db)
        .await?;
    Post::new()
        .set(Post::person_id, mid.id)
        .set(Post::title, "mid post")
        .create()
        .on(db)
        .await?;
    Post::new()
        .set(Post::person_id, low.id)
        .set(Post::title, "low post")
        .create()
        .on(db)
        .await?;
    Ok(())
}

/// `person.reports_of_reports`, `Person.joins(:report_posts).where(posts: ..)` and
/// `Person.includes(:report_posts)`.
async fn guide_repeated_table_page(db: &Db) -> Result<()> {
    let boss = Person::query()
        .order(Person::id)
        .first()
        .on(db)
        .await?
        .unwrap();
    // The target and a link of the chain are both `pk_people`.
    let names: Vec<String> = boss
        .related(Person::reports_of_reports)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, ["Low"]);

    // A join names the target; the source is the root of the query.
    let owners = Person::query()
        .joins(Person::report_posts)
        .filter(Post::title.eq("mid post"))
        .all()
        .on(db)
        .await?;
    assert_eq!(owners.len(), 1);
    assert_eq!(owners[0].name, "Boss");

    let loaded = Person::query()
        .includes(Person::report_posts)
        .order(Person::id)
        .first()
        .on(db)
        .await?
        .unwrap();
    let titles: Vec<&str> = loaded
        .report_posts()
        .iter()
        .map(|p| p.title.as_str())
        .collect();
    assert_eq!(titles, ["mid post"]);

    // `exists` reads the chain in a subquery; its `pk_people` is not the outer row's.
    let managers: Vec<String> = Person::filter(Person::report_posts.exists())
        .order(Person::id)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(managers, ["Boss", "Mid"]);
    // A join that ends in the table the query reads is read under an alias (D698): the statement
    // is valid, the typed columns keep naming the root.
    let bosses: Vec<String> = Person::query()
        .joins(Person::reports_of_reports)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(bosses, ["Boss"]);
    // The same for a one-link self reference in a subquery (`Person.reports.exists`).
    // Rails `Person.where.associated(:reports)` joins the table to itself under an alias: it works.
    let reporting = Person::filter(Person::reports.exists())
        .distinct()
        .all()
        .on(db)
        .await?;
    assert_eq!(
        reporting
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["Boss", "Mid"]
    );
    // The same through a two-hop self reference: the join form aliases every hop.
    let deep = Person::filter(Person::reports_of_reports.exists())
        .distinct()
        .all()
        .on(db)
        .await?;
    assert_eq!(
        deep.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["Boss"]
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    guide_repeated_table_page(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("pk_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    guide_repeated_table_page(&db).await?;
    for statement in ["DROP TABLE pk_posts", "DROP TABLE pk_people"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
