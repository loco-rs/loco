//! `Built::read` (unit CW, D459): an unsaved row reads an attribute as a record from `new`
//! does. Behaviour only, no SQL is rendered. SQLite always; Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §159 is `guide_built_read`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "cw_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: Option<String>,
    #[column(default)]
    pub uses: i32,
    #[column(default)]
    pub label: Option<String>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE cw_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     name TEXT, uses INTEGER NOT NULL DEFAULT 0, label TEXT DEFAULT 'x')",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS cw_tags",
    "CREATE TABLE cw_tags (id bigserial PRIMARY KEY, name text, uses integer NOT NULL DEFAULT 0, \
     label text DEFAULT 'x')",
];

/// `Tag.where(name: "a").build`: the value set, the column default, and nil.
fn guide_built_read() {
    let built = Tag::query().filter(Tag::name.eq("a")).build(Tag::new());
    assert_eq!(built.read(Tag::name).as_deref(), Some("a"));
    assert_eq!(built.read(Tag::uses), Some(0));
    // A nullable column with a default is not guessed.
    assert_eq!(built.read(Tag::label), None);
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_built_read();
    // What the row reads is what it holds once inserted.
    let saved = Tag::query()
        .filter(Tag::name.eq("a"))
        .build(Tag::new())
        .create()
        .on(db)
        .await?;
    assert_eq!(saved.uses, 0);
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
        eprintln!("cw_built_read: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE cw_tags").run().on(&db).await?;
    Ok(())
}
