//! Regressions for the G1 review (research/orm-eval/state/review/G1-*.md). Each
//! check names the finding it pins. The checks run on SQLite always and on Postgres
//! when `ORM_PG_URL` is set.
//!
//! Expected values are computed from the unwindowed rows the same database returned,
//! not typed in. The compile-time halves of the findings are `tests/ui/g1_*.rs`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{raw, ConnectOptions, ManyRows, OneRow, Sort};
use loco_orm::{Dialect, Model, Primary, Transact};

/// Guide alignment: an application model named `Order`, glob-imported next to the
/// prelude, is not ambiguous (the sort term is `loco_orm::Sort`, not in the prelude).
mod shop {
    use loco_orm::prelude::*;

    #[model(table_name = "g1_orders")]
    pub struct Order {
        pub id: Id<Order>,
        pub total: i32,
    }
}
use shop::*;

#[model(table_name = "g1_items")]
#[has_many(parts: Part)]
pub struct Item {
    pub id: Id<Item>,
    pub label: String,
    pub rank: Option<i32>,
    pub a: i32,
    pub b: Option<i32>,
    pub grp: i32,
}

#[model(table_name = "g1_parts")]
#[belongs_to(item: Item)]
pub struct Part {
    pub id: Id<Part>,
    pub item_id: Id<Item>,
    pub name: String,
}

// TODO(spec §10): the schema is plain DDL until the migration builder exists.
const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE g1_items (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL, \
     rank INTEGER, a INTEGER NOT NULL, b INTEGER, grp INTEGER NOT NULL)",
    "CREATE TABLE g1_parts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     item_id INTEGER NOT NULL REFERENCES g1_items(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS g1_parts",
    "DROP TABLE IF EXISTS g1_items",
    "CREATE TABLE g1_items (id bigserial PRIMARY KEY, label text NOT NULL, \
     rank integer, a integer NOT NULL, b integer, grp integer NOT NULL)",
    "CREATE TABLE g1_parts (id bigserial PRIMARY KEY, \
     item_id bigint NOT NULL REFERENCES g1_items(id), name text NOT NULL)",
];

async fn seed(db: &Db) -> Result<()> {
    let rows: [(&str, Option<i32>, i32, Option<i32>, i32); 5] = [
        ("one", Some(10), 1, Some(1), 1),
        ("two", None, 2, None, 1),
        ("three", Some(30), 3, Some(3), 2),
        ("four", None, 4, Some(4), 2),
        ("five", Some(20), 5, None, 3),
    ];
    for (label, rank, a, b, grp) in rows {
        let item = Item::new()
            .set(Item::label, label)
            .set(Item::rank, rank)
            .set(Item::a, a)
            .set(Item::b, b)
            .set(Item::grp, grp)
            .create()
            .on(db)
            .await?;
        for name in ["x", "y"] {
            Part::new()
                .set(Part::item_id, item.id)
                .set(Part::name, name)
                .create()
                .on(db)
                .await?;
        }
    }
    Ok(())
}

/// G1-M1, G1-M2: `last()` is the last row of what `all()` returns, whatever the NULL
/// placement and the window; `limit(0)` matches nothing.
async fn last_and_first_respect_order_and_window(db: &Db) -> Result<()> {
    let nulls_last = Item::query().order((Item::rank.asc().nulls_last(), Item::id));
    let all = nulls_last.clone().all().on(db).await?;
    assert_eq!(nulls_last.last().on(db).await?.as_ref(), all.last());

    let nulls_first = Item::query().order((Item::rank.desc().nulls_first(), Item::id.desc()));
    let all = nulls_first.clone().all().on(db).await?;
    assert_eq!(nulls_first.last().on(db).await?.as_ref(), all.last());

    let limited = Item::query().order(Item::id).limit(2);
    let all = limited.clone().all().on(db).await?;
    assert_eq!(all.len(), 2);
    assert_eq!(limited.last().on(db).await?.as_ref(), all.last());

    let window = Item::query().order(Item::id.desc()).offset(1).limit(3);
    let all = window.clone().all().on(db).await?;
    assert_eq!(window.clone().last().on(db).await?.as_ref(), all.last());
    assert_eq!(window.first().on(db).await?.as_ref(), all.first());

    let skipped = Item::query().order(Item::id).offset(3);
    let all = skipped.clone().all().on(db).await?;
    assert_eq!(skipped.last().on(db).await?.as_ref(), all.last());

    assert_eq!(Item::query().limit(0).first().on(db).await?, None);
    assert_eq!(Item::query().limit(0).last().on(db).await?, None);
    Ok(())
}

fn length<T>(rows: &[T]) -> i64 {
    i64::try_from(rows.len()).unwrap()
}

/// G1-M3, DX-M3: `count()` is the number of rows `all()` returns, for windowed,
/// distinct and grouped queries; `paginate` totals a distinct query.
#[allow(
    clippy::cast_sign_loss,
    reason = "the test values are small and in range"
)]
async fn count_matches_the_rows(db: &Db) -> Result<()> {
    let limited = Item::query().order(Item::id).limit(2);
    assert_eq!(
        limited.clone().count().on(db).await?,
        length(&limited.all().on(db).await?)
    );

    let skipped = Item::query().order(Item::id).offset(4);
    assert_eq!(
        skipped.clone().count().on(db).await?,
        length(&skipped.all().on(db).await?)
    );
    assert_eq!(Item::query().limit(0).count().on(db).await?, 0);

    let distinct = Item::query().joins(Item::parts).distinct();
    let rows = distinct.clone().all().on(db).await?;
    let joined = Item::query().joins(Item::parts).all().on(db).await?;
    assert!(rows.len() < joined.len());
    assert_eq!(distinct.clone().count().on(db).await?, length(&rows));
    let page = distinct.order(Item::id).paginate(1, 2).on(db).await?;
    assert_eq!(page.total_items, length(&rows) as u64);
    assert_eq!(page.items.len(), 2);

    let groups = Item::query().select(Item::grp).distinct();
    assert_eq!(
        groups.clone().count().on(db).await?,
        length(&groups.all().on(db).await?)
    );

    let grouped = Item::query().group(Item::grp).select((Item::grp, count()));
    let rows: Vec<(i32, i64)> = grouped.clone().all().on(db).await?;
    assert!(rows.len() < 5);
    assert_eq!(grouped.count().on(db).await?, length(&rows));
    Ok(())
}

async fn labelled(label: &str, db: &impl Executor) -> Result<i64> {
    Item::filter(Item::label.eq(label)).count().on(db).await
}

async fn add<E: Primary>(label: &str, db: &E) -> Result<Item> {
    Item::new()
        .set(Item::label, label)
        .set(Item::a, 0)
        .set(Item::grp, 9)
        .create()
        .on(db)
        .await
}

/// Layering M1: a savepoint `rollback` that is dropped before it ran, or part way,
/// still rolls the savepoint back.
async fn savepoint_rollback_survives_cancellation(db: &Db) -> Result<()> {
    let tx = db.begin().await?;
    let savepoint = tx.begin_savepoint().await?;
    add("cancelled-unpolled", &savepoint).await?;
    drop(savepoint.rollback());
    assert_eq!(labelled("cancelled-unpolled", &tx).await?, 0);

    let savepoint = tx.begin_savepoint().await?;
    add("cancelled-polled", &savepoint).await?;
    // Polled once at most: whether or not the statement got through, the work of
    // the savepoint must be gone.
    let _ = tokio::time::timeout(Duration::ZERO, savepoint.rollback()).await;
    assert_eq!(labelled("cancelled-polled", &tx).await?, 0);

    let savepoint = tx.begin_savepoint().await?;
    add("kept", &savepoint).await?;
    savepoint.commit().await?;
    tx.commit().await?;
    assert_eq!(labelled("kept", db).await?, 1);
    Item::filter(Item::label.eq("kept"))
        .delete_all()
        .on(db)
        .await?;
    Ok(())
}

/// Layering M2: `commit()` on a transaction marked rollback-only rolls back and says
/// so.
async fn commit_honours_rollback_only(db: &Db) -> Result<()> {
    let tx = db.begin().await?;
    add("rollback-only", &tx).await?;
    tx.set_rollback_only();
    assert!(matches!(tx.commit().await, Err(Error::RolledBack)));
    assert_eq!(labelled("rollback-only", db).await?, 0);

    let tx = db.begin().await?;
    let savepoint = tx.begin_savepoint().await?;
    add("rollback-only-savepoint", &savepoint).await?;
    savepoint.set_rollback_only();
    assert!(matches!(savepoint.commit().await, Err(Error::RolledBack)));
    tx.commit().await?;
    assert_eq!(labelled("rollback-only-savepoint", db).await?, 0);
    Ok(())
}

/// G1-M5, layering M3: callbacks registered in a savepoint run only when the
/// savepoint's work is committed.
async fn after_commit_follows_the_savepoint(db: &Db) -> Result<()> {
    let rolled_back = Arc::new(AtomicUsize::new(0));
    let released = Arc::new(AtomicUsize::new(0));
    let dropped = Arc::new(AtomicUsize::new(0));
    let outer = Arc::new(AtomicUsize::new(0));

    let tx = db.begin().await?;
    {
        let seen = Arc::clone(&outer);
        tx.after_commit(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
    }
    let savepoint = tx.begin_savepoint().await?;
    {
        let seen = Arc::clone(&rolled_back);
        savepoint.after_commit(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
    }
    savepoint.rollback().await?;

    let savepoint = tx.begin_savepoint().await?;
    {
        let seen = Arc::clone(&released);
        savepoint.after_commit(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
    }
    savepoint.commit().await?;

    {
        let savepoint = tx.begin_savepoint().await?;
        let seen = Arc::clone(&dropped);
        savepoint.after_commit(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
    }
    tx.commit().await?;

    let ran = |counter: &Arc<AtomicUsize>| counter.load(Ordering::SeqCst) > 0;
    assert!(ran(&outer));
    assert!(ran(&released));
    assert!(!ran(&rolled_back));
    assert!(!ran(&dropped));
    Ok(())
}

/// G1-M4, layering M4: nothing that changes rows goes through a replica, and the
/// replica is a pool of its own.
async fn replica_is_read_only(db: &Db) -> Result<()> {
    let replica = db.replica();
    assert_eq!(
        Item::count().on(&replica).await?,
        Item::count().on(db).await?
    );
    // `raw::execute(..).run(&replica)` and `create(&replica)` do not compile:
    // tests/ui/g1_replica_raw_execute, g1_replica_create.
    Ok(())
}

/// Layering M5, G1-N2: arithmetic is nullable when either side is. The annotation
/// is the check: with the right-hand side's nullability dropped this is `Vec<i32>`
/// and the NULL rows fail to decode.
async fn arithmetic_joins_nullability(db: &Db) -> Result<()> {
    let sums: Vec<Option<i32>> = Item::query()
        .order(Item::id)
        .select(Item::a + Item::b)
        .all()
        .on(db)
        .await?;
    let rows = Item::query().order(Item::id).all().on(db).await?;
    let expected: Vec<Option<i32>> = rows.iter().map(|r| r.b.map(|b| r.a + b)).collect();
    assert_eq!(sums, expected);
    assert!(sums.contains(&None));

    let plain: Vec<i32> = Item::query()
        .order(Item::id)
        .select(Item::a + 1)
        .all()
        .on(db)
        .await?;
    assert_eq!(plain, rows.iter().map(|r| r.a + 1).collect::<Vec<_>>());
    Ok(())
}

/// G1-N1: a bulk write with no filter is refused until `.all_rows()` says it is
/// meant.
async fn bulk_writes_need_a_filter(db: &Db) -> Result<()> {
    let before = Part::count().on(db).await?;
    let nothing: Option<Cond<Part>> = None;

    let deleted = Part::query()
        .filter(nothing.clone())
        .delete_all()
        .on(db)
        .await;
    assert!(matches!(
        deleted,
        Err(Error::UnfilteredWrite {
            operation: "delete_all"
        })
    ));
    let updated = Part::query()
        .filter(nothing)
        .change()
        .set(Part::name, "z")
        .update_all()
        .on(db)
        .await;
    assert!(matches!(
        updated,
        Err(Error::UnfilteredWrite {
            operation: "update_all"
        })
    ));
    assert!(matches!(
        Part::query().delete_all().on(db).await,
        Err(Error::UnfilteredWrite { .. })
    ));
    assert_eq!(Part::count().on(db).await?, before);
    assert_eq!(Part::filter(Part::name.eq("z")).count().on(db).await?, 0);

    let written = Part::query()
        .all_rows()
        .change()
        .set(Part::name, "z")
        .update_all()
        .on(db)
        .await?;
    assert_eq!(i64::try_from(written).unwrap(), before);
    let removed = Part::query().all_rows().delete_all().on(db).await?;
    assert_eq!(i64::try_from(removed).unwrap(), before);
    assert_eq!(Part::count().on(db).await?, 0);
    Ok(())
}

/// DX-M6: one function runs on anything that can open a transaction; on a
/// transaction the nested call is a savepoint, so its failure undoes only its own
/// work.
async fn add_in_transaction<E: Transact>(label: &str, fail: bool, db: &E) -> Result<()> {
    db.transaction(async |tx| {
        add(label, tx).await?;
        if fail {
            return Err(Error::not_found("deliberate"));
        }
        Ok(())
    })
    .await
}

async fn transactions_compose(db: &Db) -> Result<()> {
    add_in_transaction("composed-db", false, db).await?;
    assert_eq!(labelled("composed-db", db).await?, 1);

    db.transaction(async |tx| {
        add("composed-outer", tx).await?;
        assert!(add_in_transaction("composed-inner", true, tx)
            .await
            .is_err());
        tx.transaction(async |inner| {
            add("composed-kept", inner).await?;
            Ok(())
        })
        .await
    })
    .await?;
    assert_eq!(labelled("composed-outer", db).await?, 1);
    assert_eq!(labelled("composed-inner", db).await?, 0);
    assert_eq!(labelled("composed-kept", db).await?, 1);

    Item::filter(Item::grp.eq(9)).delete_all().on(db).await?;
    Ok(())
}

/// DX-M7: the row type of an eager load has a name.
fn part_names(item: &item::With<(item::parts,)>) -> Vec<&str> {
    item.parts().iter().map(|p| p.name.as_str()).collect()
}

async fn loaded_rows_have_a_name(db: &Db) -> Result<()> {
    let items: Vec<item::With<(item::parts,)>> = Item::query()
        .order(Item::id)
        .includes(Item::parts.order(Part::id))
        .all()
        .on(db)
        .await?;
    let parts = Part::query().order(Part::id).all().on(db).await?;
    for item in &items {
        let expected: Vec<&str> = parts
            .iter()
            .filter(|p| p.item_id == item.id)
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(part_names(item), expected);
    }
    Ok(())
}

/// DX-N1: "find or 404" without building the error by hand.
async fn required_names_the_model(db: &Db) -> Result<()> {
    let first = Item::query().order(Item::id).first().on(db).await?.unwrap();
    let found = Item::filter(Item::grp.ge(0))
        .find_by(Item::label.eq(first.label.as_str()))
        .on(db)
        .await
        .required()?;
    assert_eq!(found, first);
    let again = Item::find_by(Item::label.eq(first.label.as_str()))
        .on(db)
        .await
        .required()?;
    assert_eq!(again, first);

    let missing = Item::query()
        .includes(Item::parts)
        .find_by(Item::label.eq("no such label"))
        .on(db)
        .await
        .required();
    assert!(matches!(missing, Err(Error::NotFound { model, .. }) if model == Item::NAME));
    let missing = Item::find_by(Item::label.eq("no such label"))
        .on(db)
        .await
        .required();
    assert!(matches!(missing, Err(Error::NotFound { model, .. }) if model == Item::NAME));
    Ok(())
}

/// Guide alignment: a changeset and a sort term have names an application can write.
fn relabel(changes: ItemChangeset<OneRow>, label: &str) -> ItemChangeset<OneRow> {
    changes.set(Item::label, label)
}

fn regroup(changes: ItemChangeset<ManyRows>) -> ItemChangeset<ManyRows> {
    changes.set(Item::grp, 8)
}

async fn changesets_have_a_name(db: &Db) -> Result<()> {
    assert_eq!(Order::TABLE, "g1_orders");
    let by_label: Sort<Item, _> = Item::label.desc();
    let first = Item::query().order(by_label).first().on(db).await?.unwrap();
    let changes: <Item as Model>::Changes<OneRow> = first.clone().change();
    let renamed = relabel(changes, "renamed").update().on(db).await?;
    assert_eq!(renamed.label, "renamed");
    let restored = relabel(renamed.change(), &first.label)
        .update()
        .on(db)
        .await?;
    assert_eq!(restored, first);
    let matched = regroup(Item::filter(Item::label.eq("no such label")).change())
        .update_all()
        .on(db)
        .await?;
    assert_eq!(matched, 0);
    Ok(())
}

/// G1-coherence 6, 7, 10: one raw verb each for rows and for row counts, the model
/// has the query's terminals, and validation errors are keyed by column constants.
async fn one_spelling_each(db: &Db) -> Result<()> {
    let total = Item::count().on(db).await?;
    let counted: (i64,) = raw::query("SELECT COUNT(*) FROM g1_items")
        .one()
        .on(db)
        .await?;
    assert_eq!(counted.0, total);
    let text = match db.dialect() {
        Dialect::Postgres => "SELECT * FROM g1_items WHERE grp >= $1 ORDER BY id",
        _ => "SELECT * FROM g1_items WHERE grp >= ? ORDER BY id",
    };
    let rows = raw::query::<Item>(text).bind(0_i32).all().on(db).await?;
    assert_eq!(rows, Item::query().order(Item::id).all().on(db).await?);
    let labels: Vec<(String, Option<i32>)> =
        raw::query("SELECT label, b FROM g1_items ORDER BY id")
            .all()
            .on(&db.replica())
            .await?;
    assert_eq!(labels.len(), rows.len());
    assert_eq!(
        raw::execute("DELETE FROM g1_items WHERE label = 'no such label'")
            .run()
            .on(db)
            .await?,
        0
    );

    assert_eq!(Item::first().on(db).await?, rows.first().cloned());
    assert_eq!(Item::last().on(db).await?, rows.last().cloned());
    assert_eq!(Item::exists().on(db).await?, total > 0);
    let ids = Item::ids().on(db).await?;
    assert_eq!(ids.len(), rows.len());
    let some = Item::find_many(ids.iter().copied().take(2)).on(db).await?;
    assert_eq!(some.len(), rows.len().min(2));
    let page = Item::paginate(1, 2).on(db).await?;
    assert_eq!(page.items.len(), rows.len().min(2));
    // Page 0 is page 1 (kaminari): never an error.
    assert_eq!(Item::paginate(0, 2).on(db).await?.page, 1);

    let mut errors = loco_orm::error::ValidationErrors::new();
    errors.add(Item::label, "is taken");
    errors.add_base("order", "is closed");
    assert_eq!(errors.on(Item::label).collect::<Vec<_>>(), ["is taken"]);
    assert_eq!(errors.on(Item::grp).count(), 0);
    assert_eq!(errors.iter().count(), 2);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    seed(db).await?;
    last_and_first_respect_order_and_window(db).await?;
    count_matches_the_rows(db).await?;
    savepoint_rollback_survives_cancellation(db).await?;
    commit_honours_rollback_only(db).await?;
    after_commit_follows_the_savepoint(db).await?;
    replica_is_read_only(db).await?;
    arithmetic_joins_nullability(db).await?;
    transactions_compose(db).await?;
    loaded_rows_have_a_name(db).await?;
    required_names_the_model(db).await?;
    one_spelling_each(db).await?;
    changesets_have_a_name(db).await?;
    bulk_writes_need_a_filter(db).await?;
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
        eprintln!("regress_g1: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE g1_parts").run().on(&db).await?;
    raw::execute("DROP TABLE g1_items").run().on(&db).await?;
    Ok(())
}

/// Layering M4: `replica_url` gives the replica a pool of its own. Two in-memory
/// SQLite databases share nothing, so the replica does not see the primary's table.
#[tokio::test]
async fn replica_url_is_a_separate_pool() -> Result<()> {
    let options = ConnectOptions::new("sqlite::memory:").replica_url("sqlite::memory:");
    let db = Db::connect_with(options).await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    add("primary-only", &db).await?;
    assert_eq!(Item::count().on(&db).await?, 1);
    assert!(Item::count().on(&db.replica()).await.is_err());
    Ok(())
}
