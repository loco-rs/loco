//! `create_fixtures` cache: an unchanged, already-loaded set is skipped; a changed
//! one (or an invalidated cache) loads again.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::{FixtureCache, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fxk_users")]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[model(table_name = "fxk_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

/// A set is named by its file, its folder or the name it was asked for; YAML given as text by its table.
#[test]
fn a_set_has_a_name() -> Result<()> {
    let root = std::env::temp_dir().join(format!("fxk_names_{}", std::process::id()));
    std::fs::create_dir_all(root.join("people")).unwrap();
    for file in ["members.yml", "people/a.yml"] {
        std::fs::write(root.join(file), "a:\n  name: A\n").unwrap();
    }
    let fx = || Fixtures::new().table::<Note>("{}").unwrap();
    assert_eq!(fx().names(), ["fxk_notes"]);
    let file = fx().table_file::<User>(root.join("members.yml"))?;
    assert_eq!(file.name::<User>(), Some("members"));
    assert_eq!(file.table_name::<User>(), Some("fxk_users"));
    assert_eq!(file.names(), ["fxk_notes", "members"]);
    let folder = fx().table_dir::<User>(root.join("people"))?;
    assert_eq!(folder.name::<User>(), Some("people"));
    let named = fx().table_named::<User>(&root, "people")?;
    assert_eq!(named.name::<User>(), Some("people"));
    assert_eq!(fx().name::<User>(), None);
    std::fs::remove_dir_all(&root).unwrap();
    Ok(())
}

async fn names(db: &Db) -> Result<Vec<String>> {
    let mut v: Vec<String> = User::query()
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|u| u.name)
        .collect();
    v.sort();
    Ok(v)
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let pk = match dialect {
        Dialect::Sqlite => "INTEGER PRIMARY KEY",
        _ => "bigint PRIMARY KEY",
    };
    raw::execute("DROP TABLE IF EXISTS fxk_users")
        .run()
        .on(db)
        .await?;
    raw::execute(&format!(
        "CREATE TABLE fxk_users (id {pk}, name text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;

    let cache = FixtureCache::new();
    let one = Fixtures::new().table::<User>("a:\n  name: A\n")?;

    // First load writes; the second is skipped even though the data was changed meanwhile.
    assert_eq!(cache.load(&one).on(db).await?, Some(1));
    assert!(cache.loaded(&one));
    raw::execute("UPDATE fxk_users SET name = 'edited'")
        .run()
        .on(db)
        .await?;
    assert_eq!(
        cache.load(&one).on(db).await?,
        None,
        "unchanged set is skipped"
    );
    assert_eq!(names(db).await?, ["edited"]);

    // A changed set loads again, replacing the old rows.
    let two = Fixtures::new().table::<User>("a:\n  name: A\nb:\n  name: B\n")?;
    assert_ne!(one.fingerprint(), two.fingerprint());
    assert_eq!(cache.load(&two).on(db).await?, Some(2));
    assert_eq!(names(db).await?, ["A", "B"]);

    // Invalidation forces a reload of the same set.
    cache.invalidate();
    assert!(!cache.loaded(&two));
    raw::execute("UPDATE fxk_users SET name = 'edited'")
        .run()
        .on(db)
        .await?;
    assert_eq!(cache.load(&two).on(db).await?, Some(2));
    assert_eq!(names(db).await?, ["A", "B"]);

    // A clone shares the cache.
    let shared = cache.clone();
    assert_eq!(shared.load(&two).on(db).await?, None);

    // A set of another table leaves it loaded; one that shares a table with it does not.
    raw::execute("DROP TABLE IF EXISTS fxk_notes")
        .run()
        .on(db)
        .await?;
    raw::execute(&format!(
        "CREATE TABLE fxk_notes (id {pk}, body text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    let notes = Fixtures::new().table::<Note>("n:\n  body: hi\n")?;
    assert_eq!(cache.load(&notes).on(db).await?, Some(1));
    assert!(cache.loaded(&notes) && cache.loaded(&two));
    assert_eq!(cache.load(&two).on(db).await?, None);
    assert_eq!(cache.load(&one).on(db).await?, Some(1));
    assert!(cache.loaded(&notes) && !cache.loaded(&two));
    // A load that fails takes back what it did, the emptied tables too: what they held is loaded still.
    let before = names(db).await?;
    let broken = Fixtures::new().table::<User>("a:\n  nickname: A\n")?;
    assert!(cache.load(&broken).on(db).await.is_err());
    assert!(cache.loaded(&notes) && cache.loaded(&one) && !cache.loaded(&broken));
    assert_eq!(names(db).await?, before);
    raw::execute("DROP TABLE fxk_notes").run().on(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, Dialect::Postgres).await
}
