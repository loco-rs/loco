//! Unit SC (D246, D279): `none` is a flag on the query (Rails `@none`), not a filter term, so
//! `invert_where`, `unscope(Where)`, `merge` and `or` cannot turn it into "every row", and a
//! bulk write on it sends nothing and answers `0` before the statement is even built.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Clause;

#[model(table = "scn_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

async fn setup() -> Result<(Db, Arc<Mutex<Vec<String>>>)> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute(
        "CREATE TABLE scn_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
         deleted_at TEXT, created_at TEXT, updated_at TEXT)",
    )
    .run(&db)
    .await?;
    raw::execute("INSERT INTO scn_items (name) VALUES ('a'), ('b'), ('c')")
        .run(&db)
        .await?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    Ok((db, seen))
}

#[tokio::test]
async fn none_survives_invert_where_unscope_and_bulk_writes() -> Result<()> {
    let (db, seen) = setup().await?;
    let db = &db;

    assert_eq!(Item::none().invert_where().delete_all(db).await?, 0);
    assert_eq!(
        Item::none().invert_where().change().name("x").update_all(db).await?,
        0
    );
    assert_eq!(Item::none().unscope(Clause::Where).delete_all(db).await?, 0);
    assert_eq!(
        Item::none().unscope(Clause::Where).change().name("x").update_all(db).await?,
        0
    );
    assert_eq!(Item::none().change().touch_all(None, db).await?, 0);
    assert_eq!(Item::none().force_delete_all(db).await?, 0);
    assert_eq!(Item::none().invert_where().force_delete_all(db).await?, 0);
    // Rails `return 0 if @none`: a shape a bulk write cannot express is still `0`.
    assert_eq!(Item::none().distinct().delete_all(db).await?, 0);
    assert_eq!(
        Item::none().distinct().change().name("x").update_all(db).await?,
        0
    );
    // `merge` carries the flag, `or` keeps it only when both sides have it.
    assert_eq!(Item::query().merge(Item::none()).delete_all(db).await?, 0);
    assert_eq!(Item::none().or(Item::none()).delete_all(db).await?, 0);
    assert_eq!(Item::none().unscope(Clause::Where).all(db).await?.len(), 0);
    assert_eq!(seen.lock().unwrap().len(), 0);
    assert_eq!(Item::query().count(db).await?, 3);
    Ok(())
}

#[tokio::test]
async fn or_with_a_live_query_is_not_none() -> Result<()> {
    let (db, _) = setup().await?;
    let both = Item::none().or(Item::query());
    assert_eq!(both.all(&db).await?.len(), 3);
    Ok(())
}
