//! `create_or_find_by` and `find_or_create_by` over a model with a `unique` validation (unit XE, D1893).
//! Rails' `create_or_find_by` is `transaction(requires_new: true) { create(attributes) } rescue RecordNotUnique
//! { find_by!(attributes) }` (activerecord relation.rb `create_or_find_by`): a failed validation is not an
//! exception, `create` returns the invalid record, so no row is read back. Loco returns the validation error;
//! only the database's unique violation reads the row back. Also `Select::exactly_one` (Rails `select(..).one?`
//! is `limit(2).count == 1`). Corpus `findcreate.06` diffs both against `ActiveRecord`.
//! SQLite always, Postgres when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xe_fc_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    #[validate(presence, uniqueness)]
    pub name: String,
}

#[model(table_name = "xe_fc_users")]
pub struct Person {
    pub id: Id<Person>,
    pub email: String,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE xe_fc_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE)",
    "CREATE TABLE xe_fc_users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL UNIQUE, name TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS xe_fc_tags",
    "DROP TABLE IF EXISTS xe_fc_users",
    "CREATE TABLE xe_fc_tags (id bigserial PRIMARY KEY, name text NOT NULL UNIQUE)",
    "CREATE TABLE xe_fc_users (id bigserial PRIMARY KEY, email text NOT NULL UNIQUE, name text NOT NULL)",
];

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Tag::new().set(Tag::name, "rust").create().on(db).await?;
    Person::new()
        .set(Person::email, "a@x.io")
        .set(Person::name, "Ann")
        .create()
        .on(db)
        .await?;
    Person::new()
        .set(Person::email, "b@x.io")
        .set(Person::name, "Bea")
        .create()
        .on(db)
        .await?;

    // The validation says `taken` before the INSERT: the error comes back, no row is read.
    let taken = Tag::query()
        .create_or_find_by(Tag::name.eq("rust"), Tag::new())
        .on(db)
        .await;
    assert!(
        taken
            .as_ref()
            .err()
            .is_some_and(|e| e.validation().is_some()),
        "{taken:?}"
    );
    // `find_or_create_by` finds the row first and never reaches the INSERT.
    let (found, created) = Tag::query()
        .find_or_create_by(Tag::name.eq("rust"), Tag::new())
        .on(db)
        .await?;
    assert_eq!((found.name.as_str(), created), ("rust", false));
    assert_eq!(Tag::query().count().on(db).await?, 1);

    // The database's unique violation reads the row back (no validation to answer first).
    let (found, created) = Person::query()
        .create_or_find_by(
            Person::email.eq("a@x.io"),
            Person::new().set(Person::name, "Dup"),
        )
        .on(db)
        .await?;
    assert_eq!((found.name.as_str(), created), ("Ann", false));
    // ... and a row that differs on another attribute of the condition is `RecordNotFound`.
    let missing = Person::query()
        .create_or_find_by(
            Person::email.eq("a@x.io") & Person::name.eq("Zed"),
            Person::new(),
        )
        .on(db)
        .await;
    assert!(
        matches!(missing, Err(Error::NotFound { .. })),
        "{missing:?}"
    );

    // `select(..).one?`: exactly one row, counted to two.
    assert!(
        Person::filter(Person::name.eq("Ann"))
            .select(Person::name)
            .distinct()
            .exactly_one()
            .on(db)
            .await?
    );
    assert!(
        !Person::query()
            .select(Person::name)
            .distinct()
            .exactly_one()
            .on(db)
            .await?
    );
    assert!(
        !Person::filter(Person::name.eq("none"))
            .select(Person::name)
            .exactly_one()
            .on(db)
            .await?
    );
    Ok(())
}

#[tokio::test]
async fn create_or_find_by_validation() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    Box::pin(run(&db, &SQLITE_DDL)).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xe_find_create: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(run(&db, &POSTGRES_DDL)).await?;
    raw::execute("DROP TABLE xe_fc_tags").run().on(&db).await?;
    raw::execute("DROP TABLE xe_fc_users").run().on(&db).await?;
    Ok(())
}
