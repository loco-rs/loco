//! Unit PK (D190): a `through` chain that visits one table twice reads it under an alias.
//! A join names the target by its own name and the earlier visits of the table by
//! `<table>_<n>`; `related`, `with` and `exists` do the same inside the chain. SQL snapshots for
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
#[model(table = "pk_people")]
#[has_many(reports: Person, foreign_key = manager_id)]
#[has_many(posts: Post, foreign_key = person_id)]
#[has_many(report_posts: Post, through = reports, source = posts)]
#[has_many(reports_of_reports: Person, through = reports, source = reports)]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
    pub manager_id: Option<Id<Person>>,
}

#[model(table = "pk_posts")]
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
            .join(Person::report_posts)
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
        raw::execute(statement).run(db).await?;
    }
    let boss = Person::new().name("Boss").create(db).await?;
    let mid = Person::new()
        .name("Mid")
        .manager_id(boss.id)
        .create(db)
        .await?;
    let low = Person::new()
        .name("Low")
        .manager_id(mid.id)
        .create(db)
        .await?;
    Post::new()
        .person_id(mid.id)
        .title("mid post")
        .create(db)
        .await?;
    Post::new()
        .person_id(low.id)
        .title("low post")
        .create(db)
        .await?;
    Ok(())
}

/// `person.reports_of_reports`, `Person.joins(:report_posts).where(posts: ..)` and
/// `Person.includes(:report_posts)`.
async fn guide_repeated_table_page(db: &Db) -> Result<()> {
    let boss = Person::query()
        .order_by(Person::id)
        .first(db)
        .await?
        .unwrap();
    // The target and a link of the chain are both `pk_people`.
    let names: Vec<String> = boss
        .related(Person::reports_of_reports)
        .all(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, ["Low"]);

    // A join names the target; the source is the root of the query.
    let owners = Person::query()
        .join(Person::report_posts)
        .filter(Post::title.eq("mid post"))
        .all(db)
        .await?;
    assert_eq!(owners.len(), 1);
    assert_eq!(owners[0].name, "Boss");

    let loaded = Person::query()
        .with(Person::report_posts)
        .order_by(Person::id)
        .first(db)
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
        .order_by(Person::id)
        .all(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(managers, ["Boss", "Mid"]);
    // A join that ends in the table the query reads is read under an alias (D698): the statement
    // is valid, the typed columns keep naming the root.
    let bosses: Vec<String> = Person::query()
        .join(Person::reports_of_reports)
        .all(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(bosses, ["Boss"]);
    // The same for a one-link self reference in a subquery (`Person.reports.exists`): the target is read
    // under an alias, the outer row keeps the table's name (D1841).
    let names = |rows: Vec<Person>| rows.into_iter().map(|p| p.name).collect::<Vec<_>>();
    let with_reports = names(
        Person::filter(Person::reports.exists())
            .order_by(Person::id)
            .all(db)
            .await?,
    );
    assert_eq!(with_reports, ["Boss", "Mid"]);
    // A chain that ends in the outer row's own table is read the same way.
    let with_grand_reports = names(
        Person::filter(Person::reports_of_reports.exists())
            .order_by(Person::id)
            .all(db)
            .await?,
    );
    assert_eq!(with_grand_reports, ["Boss"]);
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
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("pk_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    guide_repeated_table_page(&db).await?;
    for statement in ["DROP TABLE pk_posts", "DROP TABLE pk_people"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
