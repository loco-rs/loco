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

#[model(table_name = "scn_items")]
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
    .run()
    .on(&db)
    .await?;
    raw::execute("INSERT INTO scn_items (name) VALUES ('a'), ('b'), ('c')")
        .run()
        .on(&db)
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

    assert_eq!(Item::none().invert_where().delete_all().on(db).await?, 0);
    assert_eq!(
        Item::none()
            .invert_where()
            .change()
            .set(Item::name, "x")
            .update_all()
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Item::none()
            .unscope(Clause::Where)
            .delete_all()
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Item::none()
            .unscope(Clause::Where)
            .change()
            .set(Item::name, "x")
            .update_all()
            .on(db)
            .await?,
        0
    );
    assert_eq!(Item::none().change().touch_all(None).on(db).await?, 0);
    assert_eq!(Item::none().force_delete_all().on(db).await?, 0);
    assert_eq!(
        Item::none()
            .invert_where()
            .force_delete_all()
            .on(db)
            .await?,
        0
    );
    // Rails `return 0 if @none`: a shape a bulk write cannot express is still `0`.
    assert_eq!(Item::none().distinct().delete_all().on(db).await?, 0);
    assert_eq!(
        Item::none()
            .distinct()
            .change()
            .set(Item::name, "x")
            .update_all()
            .on(db)
            .await?,
        0
    );
    // `merge` carries the flag, `or` keeps it only when both sides have it.
    assert_eq!(
        Item::query()
            .merge(Item::none())
            .delete_all()
            .on(db)
            .await?,
        0
    );
    assert_eq!(Item::none().or(Item::none()).delete_all().on(db).await?, 0);
    assert_eq!(
        Item::none()
            .unscope(Clause::Where)
            .all()
            .on(db)
            .await?
            .len(),
        0
    );
    assert_eq!(seen.lock().unwrap().len(), 0);
    assert_eq!(Item::query().count().on(db).await?, 3);
    Ok(())
}

/// Every destructive write and read on a `none` query, through each combinator: nothing is sent.
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard is held for the whole body on purpose"
)]
#[tokio::test]
async fn none_matrix_sends_nothing_through_every_combinator() -> Result<()> {
    let (db, seen) = setup().await?;
    let db = &db;
    let live = || Item::filter(Item::name.eq("a"));

    // touch_all and force_delete_all through invert_where / unscope(Where) / distinct.
    assert_eq!(
        Item::none()
            .invert_where()
            .change()
            .touch_all(None)
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Item::none()
            .unscope(Clause::Where)
            .change()
            .touch_all(None)
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Item::none()
            .unscope(Clause::Where)
            .force_delete_all()
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Item::none()
            .distinct()
            .change()
            .touch_all(None)
            .on(db)
            .await?,
        0
    );
    assert_eq!(Item::none().distinct().force_delete_all().on(db).await?, 0);
    assert_eq!(Item::none().distinct().all().on(db).await?.len(), 0);
    assert_eq!(Item::none().invert_where().all().on(db).await?.len(), 0);
    assert_eq!(Item::none().invert_where().count().on(db).await?, 0);

    // A CTE and a set operation on a none query.
    assert_eq!(Item::none().with_cte(&live()).all().on(db).await?.len(), 0);
    assert_eq!(Item::none().with_cte(&live()).delete_all().on(db).await?, 0);
    assert_eq!(
        Item::none()
            .with_cte(&live())
            .change()
            .set(Item::name, "x")
            .update_all()
            .on(db)
            .await?,
        0
    );
    assert!(Item::none()
        .union(live())
        .change()
        .set(Item::name, "x")
        .update_all()
        .on(db)
        .await
        .is_err());
    // loco-orm design decision (Rails has no Relation#union): a set operation is a fresh relation
    // built from both arms, so a live arm still reads and its bulk writes are Unsupported.
    assert_eq!(Item::none().union(live()).all().on(db).await?.len(), 1);
    assert!(Item::none()
        .union(live())
        .delete_all()
        .on(db)
        .await
        .is_err());

    // none on the right-hand side of a merge: still none.
    assert_eq!(live().merge(Item::none()).all().on(db).await?.len(), 0);
    assert_eq!(live().merge(Item::none()).delete_all().on(db).await?, 0);
    assert_eq!(Item::none().merge(live()).all().on(db).await?.len(), 0);
    assert_eq!(Item::none().merge(live()).delete_all().on(db).await?, 0);
    // Only the set-operation read (a fresh relation, not none) reached the database.
    {
        let sent = seen.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].contains("UNION"));
    }
    assert_eq!(Item::query().count().on(db).await?, 3);
    Ok(())
}

/// Rails `none.or(x)` is `x` and `x.or(none)` is `x`: the result is not none.
#[tokio::test]
async fn or_with_none_is_the_other_side() -> Result<()> {
    let (db, _) = setup().await?;
    let db = &db;
    let live = || Item::filter(Item::name.eq("a"));
    assert_eq!(Item::none().or(Item::query()).all().on(db).await?.len(), 3);
    assert_eq!(Item::query().or(Item::none()).all().on(db).await?.len(), 3);
    assert_eq!(live().or(Item::none()).all().on(db).await?.len(), 1);
    assert_eq!(Item::none().or(live()).all().on(db).await?.len(), 1);
    // `to_sql` renders `x`, not `(1=0) OR x`.
    assert_eq!(
        Item::none().or(live()).to_sql(db.dialect())?,
        live().to_sql(db.dialect())?
    );
    Ok(())
}
