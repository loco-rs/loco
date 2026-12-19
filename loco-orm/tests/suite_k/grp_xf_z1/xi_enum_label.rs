//! A text enum whose Rails key is not its stored text (D2801, corpus app `enumprefix`): `enum :tag, { red: "r", blue: "b" }`.
//! `#[label("red")]` names the key; `#[stored("r")]` is what the column holds. `where`, the mapping and a bulk write
//! use the stored text, `from_label` and `label()` the key. SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::DbEnum;

#[db_enum]
pub enum Tag {
    #[stored("r")]
    #[label("red")]
    Red,
    #[stored("b")]
    #[label("blue")]
    Blue,
    /// No `label`: the key is the stored text, as before.
    Plain,
}

#[model(table_name = "xi_enum_tags")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub tag: Option<Tag>,
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for s in ddl {
        raw::execute(s).run().on(db).await?;
    }
    assert_eq!(Tag::LABELS, ["red", "blue", "plain"]);
    assert_eq!(Tag::from_label("red"), Some(Tag::Red));
    assert_eq!(Tag::from_label("r"), None);
    assert_eq!(Tag::Blue.label(), "blue");
    assert_eq!(Tag::Blue.as_db(), "b");
    assert_eq!(Tag::Plain.label(), "plain");

    Item::new()
        .set(Item::name, "a")
        .set(Item::tag, Tag::Red)
        .create()
        .on(db)
        .await?;
    Item::new()
        .set(Item::name, "b")
        .set(Item::tag, Tag::Blue)
        .create()
        .on(db)
        .await?;
    let stored: Vec<(String, Option<String>)> =
        raw::query("SELECT name, tag FROM xi_enum_tags ORDER BY id")
            .all()
            .on(db)
            .await?;
    assert_eq!(
        stored,
        [
            ("a".to_owned(), Some("r".to_owned())),
            ("b".to_owned(), Some("b".to_owned()))
        ]
    );
    let red = Item::filter(Item::tag.eq(Tag::Red))
        .select(Item::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(red, ["a"]);
    Item::filter(Item::tag.eq(Tag::Red))
        .change()
        .set(Item::tag, Tag::Blue)
        .update_all()
        .on(db)
        .await?;
    let blues = Item::filter(Item::tag.eq(Tag::Blue)).count().on(db).await?;
    assert_eq!(blues, 2);
    let read = Item::query().order(Item::id).first().on(db).await?.unwrap();
    assert_eq!(read.tag.map(|t| t.label()), Some("blue"));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &["CREATE TABLE xi_enum_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, tag TEXT)"]).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_enum_label: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_enum_tags",
            "CREATE TABLE xi_enum_tags (id bigserial PRIMARY KEY, name text NOT NULL, tag text)",
        ],
    )
    .await?;
    raw::execute("DROP TABLE xi_enum_tags")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
