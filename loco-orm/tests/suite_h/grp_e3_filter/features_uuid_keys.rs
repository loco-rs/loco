//! Feature `uuid_keys` (KPI 7): a `Uuid` primary key the application generates, and a
//! `Uuid` foreign key that a relation follows. A key is never `#[column(generate)]`: the
//! caller supplies it, or on PostgreSQL the column default does (`#[column(default)]`). SQLite stores the text form, PostgreSQL
//! the `uuid` type. Guide: `basics.md` §16.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "fuk_owners")]
#[has_many(pets: Pet)]
pub struct Owner {
    #[primary_key]
    pub id: Uuid,
    pub name: String,
}

#[model(table_name = "fuk_pets")]
#[belongs_to(owner: Owner)]
pub struct Pet {
    #[primary_key]
    pub id: Uuid,
    pub owner_id: Uuid,
    pub name: String,
}

/// PostgreSQL only: the column default (`gen_random_uuid()`) makes the key.
#[model(table_name = "fuk_tokens")]
pub struct Token {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub label: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE fuk_owners (id TEXT PRIMARY KEY, name TEXT NOT NULL)",
    "CREATE TABLE fuk_pets (id TEXT PRIMARY KEY, owner_id TEXT NOT NULL REFERENCES fuk_owners(id), \
     name TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS fuk_tokens",
    "CREATE TABLE fuk_tokens (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), label text NOT NULL)",
    "DROP TABLE IF EXISTS fuk_pets",
    "DROP TABLE IF EXISTS fuk_owners",
    "CREATE TABLE fuk_owners (id uuid PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE fuk_pets (id uuid PRIMARY KEY, owner_id uuid NOT NULL REFERENCES fuk_owners(id), \
     name text NOT NULL)",
];

async fn every_check(db: &Db) -> Result<()> {
    let ann = Owner::new()
        .set(Owner::id, Uuid::new_v4())
        .set(Owner::name, "ann")
        .create()
        .on(db)
        .await?;
    let bob = Owner::new()
        .set(Owner::id, Uuid::new_v4())
        .set(Owner::name, "bob")
        .create()
        .on(db)
        .await?;
    // The keys are real uuids and differ per row.
    assert_ne!(ann.id, Uuid::nil());
    assert_ne!(ann.id, bob.id);
    assert_eq!(Owner::find(ann.id).on(db).await?.name, "ann");

    let rex = Pet::new()
        .set(Pet::id, Uuid::new_v4())
        .set(Pet::owner_id, ann.id)
        .set(Pet::name, "rex")
        .create()
        .on(db)
        .await?;
    Pet::new()
        .set(Pet::id, Uuid::new_v4())
        .set(Pet::owner_id, ann.id)
        .set(Pet::name, "tom")
        .create()
        .on(db)
        .await?;
    Pet::new()
        .set(Pet::id, Uuid::new_v4())
        .set(Pet::owner_id, bob.id)
        .set(Pet::name, "fifi")
        .create()
        .on(db)
        .await?;
    assert_ne!(rex.id, Uuid::nil());

    // The relation follows the uuid foreign key in both directions.
    let owner = rex.related(Pet::owner).sole().on(db).await?;
    assert_eq!(owner.id, ann.id);
    let mut names = ann
        .related(Owner::pets)
        .order(Pet::name)
        .select(Pet::name)
        .all()
        .on(db)
        .await?;
    names.sort();
    assert_eq!(names, ["rex", "tom"]);
    assert_eq!(
        Pet::filter(Pet::owner_id.eq(bob.id)).count().on(db).await?,
        1
    );

    // A key the caller chooses is stored as given.
    let chosen = Uuid::from_u128(0x1234_5678_9abc_def0_1234_5678_9abc_def0);
    let cy = Owner::new()
        .set(Owner::id, chosen)
        .set(Owner::name, "cy")
        .create()
        .on(db)
        .await?;
    assert_eq!(cy.id, chosen);
    assert_eq!(Owner::find(chosen).on(db).await?.name, "cy");

    // Updating and deleting go through the uuid key.
    let renamed = Owner::find(chosen)
        .on(db)
        .await?
        .change()
        .set(Owner::name, "cyrus")
        .update()
        .on(db)
        .await?;
    assert_eq!(renamed.name, "cyrus");
    Owner::find(chosen).on(db).await?.destroy().on(db).await?;
    assert!(Owner::find_by(Owner::id.eq(chosen)).on(db).await?.is_none());
    Ok(())
}

#[tokio::test]
async fn uuid_keys_generate_find_and_relate() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    every_check(&db).await?;
    if let Ok(url) = crate::common::pg_test_url() {
        let db = Db::connect(&url).await?;
        for statement in POSTGRES_DDL {
            raw::execute(statement).run().on(&db).await?;
        }
        every_check(&db).await?;
        let one = Token::new()
            .set(Token::label, "one")
            .create()
            .on(&db)
            .await?;
        let two = Token::new()
            .set(Token::label, "two")
            .create()
            .on(&db)
            .await?;
        assert_ne!(one.id, Uuid::nil());
        assert_ne!(one.id, two.id);
        assert_eq!(Token::find(two.id).on(&db).await?.label, "two");
        for statement in [
            "DROP TABLE fuk_tokens",
            "DROP TABLE fuk_pets",
            "DROP TABLE fuk_owners",
        ] {
            raw::execute(statement).run().on(&db).await?;
        }
    }
    Ok(())
}
