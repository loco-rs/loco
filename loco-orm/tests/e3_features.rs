//! Unit E3 (D170): a `belongs_to` with `dependent` (the target goes after the owner's own
//! `DELETE`), and a preload over more keys than one statement binds (chunked). Behaviour runs
//! on SQLite always and on Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md`
//! §74 is `guide_dependent_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "e3_owners")]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table = "e3_parts")]
#[belongs_to(owner: Owner)]
pub struct Part {
    pub id: Id<Part>,
    pub owner_id: Id<Owner>,
}

/// `belongs_to :owner, dependent: :destroy`.
#[model(table = "e3_parts")]
#[belongs_to(owner: Owner, dependent = delete)]
pub struct DestroyingPart {
    pub id: Id<DestroyingPart>,
    pub owner_id: Id<Owner>,
}

/// `belongs_to :owner, dependent: :delete`.
#[model(table = "e3_parts")]
#[belongs_to(owner: Owner, dependent = delete_all)]
pub struct DeletingPart {
    pub id: Id<DeletingPart>,
    pub owner_id: Id<Owner>,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE e3_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE e3_parts (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS e3_parts",
    "DROP TABLE IF EXISTS e3_owners",
    "CREATE TABLE e3_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE e3_parts (id bigserial PRIMARY KEY, owner_id bigint NOT NULL)",
];

/// `part.destroy` takes its owner with it; `part.delete`-style `delete_all` does too, in one
/// statement; a plain `belongs_to` leaves the owner alone.
async fn guide_dependent_page(db: &Db) -> Result<()> {
    let make = |name: &'static str| async move {
        let owner = Owner::new().name(name).create(db).await?;
        let part = Part::new().owner_id(owner.id).create(db).await?;
        Ok::<_, Error>((owner, part))
    };
    let (_, plain) = make("plain").await?;
    plain.delete(db).await?;
    assert_eq!(Owner::query().count(db).await?, 1);

    let (_, part) = make("destroyed").await?;
    DestroyingPart::find(Id::new(*part.id.get()), db)
        .await?
        .delete(db)
        .await?;
    assert_eq!(Owner::query().count(db).await?, 1);

    let (_, part) = make("deleted").await?;
    DeletingPart::find(Id::new(*part.id.get()), db)
        .await?
        .delete(db)
        .await?;
    assert_eq!(Owner::query().count(db).await?, 1);
    Ok(())
}

/// More keys than `BIND_CHUNK`: every parent still gets its target.
async fn chunked_preload(db: &Db, many: &str) -> Result<()> {
    raw::execute(many).run(db).await?;
    raw::execute("INSERT INTO e3_parts (owner_id) SELECT id FROM e3_owners WHERE name = 'many'")
        .run(db)
        .await?;
    let parts = Part::query().with(Part::owner).all(db).await?;
    let many_rows = parts.iter().filter(|p| p.owner().name == "many").count();
    assert_eq!(many_rows, 10_050);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run(&db).await?;
    }
    guide_dependent_page(&db).await?;
    chunked_preload(
        &db,
        "WITH RECURSIVE c(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM c WHERE n < 10050) \
         INSERT INTO e3_owners (name) SELECT 'many' FROM c",
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("e3_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run(&db).await?;
    }
    guide_dependent_page(&db).await?;
    chunked_preload(
        &db,
        "INSERT INTO e3_owners (name) SELECT 'many' FROM generate_series(1, 10050)",
    )
    .await?;
    for statement in ["DROP TABLE e3_parts", "DROP TABLE e3_owners"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
