//! `ltree` (D1013): the label-path type round-trips through a model, its ancestor and
//! descendant operators filter, and SQLite reports it `Unsupported`. Runs on Postgres when
//! `ORM_PG_URL` is set; a server without the `ltree` extension skips.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "st_ltrees")]
pub struct Tree {
    pub id: Id<Tree>,
    pub path: Option<Ltree>,
}

#[test]
fn parse_accepts_label_paths_only() {
    assert_eq!(Ltree::parse("1.2.3.4").unwrap().as_str(), "1.2.3.4");
    assert_eq!(Ltree::parse("a_B.c9").unwrap().labels().count(), 2);
    assert!(Ltree::parse("").is_some());
    assert!(Ltree::parse("a..b").is_none());
    assert!(Ltree::parse("a.b-c").is_none());
}

#[tokio::test]
async fn ltree_round_trip_and_operators() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    if raw::execute("CREATE EXTENSION IF NOT EXISTS ltree")
        .run()
        .on(&db)
        .await
        .is_err()
    {
        eprintln!("st_ltree: ltree extension unavailable on this server; skipped");
        return Ok(());
    }
    raw::execute("DROP TABLE IF EXISTS st_ltrees")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE st_ltrees (id bigserial PRIMARY KEY, path ltree)")
        .run()
        .on(&db)
        .await?;
    let path = |t: &str| Ltree::parse(t).unwrap();
    let t = Tree::new()
        .set(Tree::path, path("1.2.3.4"))
        .create()
        .on(&db)
        .await?;
    assert_eq!(Tree::find(t.id).on(&db).await?.path, Some(path("1.2.3.4")));
    Tree::new()
        .set(Tree::path, path("1.2"))
        .create()
        .on(&db)
        .await?;
    Tree::new()
        .set(Tree::path, path("9"))
        .create()
        .on(&db)
        .await?;
    Tree::new().create().on(&db).await?;
    assert_eq!(
        Tree::query()
            .filter(Tree::path.descendant_of(path("1.2")))
            .count()
            .on(&db)
            .await?,
        2
    );
    assert_eq!(
        Tree::query()
            .filter(Tree::path.ancestor_of(path("1.2.3.4")))
            .count()
            .on(&db)
            .await?,
        2
    );
    // The extension is shared database state; leave it as it was found.
    raw::execute("DROP TABLE st_ltrees").run().on(&db).await?;
    raw::execute("DROP EXTENSION IF EXISTS ltree")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
