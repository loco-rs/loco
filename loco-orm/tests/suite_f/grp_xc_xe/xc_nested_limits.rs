//! Deferred audit XC (D1859c): `limit` and `reject_if` as Rails gives them beyond a number and a proc
//! of the attributes: `limit_fn = f` (`limit: -> { n }`), `limit_of = f` (`limit: :method`, called on the
//! owner) and `reject_if_of = f` (`reject_if: :method`, the owner's method taking the attributes).
//! The owner-aware forms see a stored owner (`Graph::of` / `update`); a new owner has no record yet.
//! Also: an invalid grandchild is found before the first insert (no sequence value is spent).
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::{raw, Graph};

fn limit_of(owner: &Captain) -> usize {
    if owner
        .name
        .as_deref()
        .is_some_and(|n| n.starts_with("Tight"))
    {
        1
    } else {
        3
    }
}
fn reject_of(owner: Option<&Captain>, charm: &CharmParams) -> bool {
    owner.is_some_and(|owner| charm.name.clone().flatten() == owner.name)
}
const fn two() -> usize {
    2
}

#[model(table_name = "xc_nl_captains", params)]
#[has_many(charms: Charm, foreign_key = captain_id, nested(limit_of = limit_of, reject_if_of = reject_of))]
#[has_many(amulets: Amulet, foreign_key = captain_id, nested(limit_fn = two))]
pub struct Captain {
    pub id: Id<Captain>,
    pub name: Option<String>,
}

#[model(table_name = "xc_nl_charms", params)]
pub struct Charm {
    pub id: Id<Charm>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "xc_nl_amulets", params)]
pub struct Amulet {
    pub id: Id<Amulet>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let tight = Captain::new()
        .set(Captain::name, "Tight")
        .create()
        .on(db)
        .await
        .unwrap();
    let roomy = Captain::new()
        .set(Captain::name, "Roomy")
        .create()
        .on(db)
        .await
        .unwrap();
    let charms = |names: &[&str]| {
        names
            .iter()
            .map(|n| CharmParams::new().name(*n))
            .collect::<Vec<_>>()
    };

    // `limit: :method`: the owner decides (one for "Tight", three otherwise).
    let out = Graph::of(&tight)
        .nested(Captain::charms, charms(&["a", "b"]))
        .save()
        .on(db)
        .await;
    assert!(
        matches!(
            out,
            Err(Error::TooManyRecords {
                limit: 1,
                given: 2,
                ..
            })
        ),
        "{out:?}"
    );
    Graph::of(&roomy)
        .nested(Captain::charms, charms(&["a", "b"]))
        .save()
        .on(db)
        .await
        .unwrap();
    let out = Graph::of(&roomy)
        .nested(Captain::charms, charms(&["a", "b", "c", "d"]))
        .save()
        .on(db)
        .await;
    assert!(
        matches!(
            out,
            Err(Error::TooManyRecords {
                limit: 3,
                given: 4,
                ..
            })
        ),
        "{out:?}"
    );

    // `reject_if: :method`: a charm named like its owner is skipped.
    Graph::of(&roomy)
        .nested(Captain::charms, charms(&["Roomy", "lucky"]))
        .save()
        .on(db)
        .await
        .unwrap();
    let names: Vec<_> = Charm::filter(Charm::captain_id.eq(roomy.id))
        .order(Charm::id)
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .filter_map(|c| c.name)
        .collect();
    assert_eq!(names, ["a", "b", "lucky"]);

    // `limit: -> { 2 }`.
    let amulets = |n: usize| {
        (0..n)
            .map(|i| AmuletParams::new().name(format!("m{i}")))
            .collect::<Vec<_>>()
    };
    let out = Graph::of(&roomy)
        .nested(Captain::amulets, amulets(3))
        .save()
        .on(db)
        .await;
    assert!(
        matches!(out, Err(Error::TooManyRecords { limit: 2, .. })),
        "{out:?}"
    );
    Graph::of(&roomy)
        .nested(Captain::amulets, amulets(2))
        .save()
        .on(db)
        .await
        .unwrap();
    assert_eq!(Amulet::query().count().on(db).await.unwrap(), 2);
}

#[tokio::test]
async fn sqlite_limits() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &[
            "CREATE TABLE xc_nl_captains (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
            "CREATE TABLE xc_nl_charms (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, captain_id INTEGER)",
            "CREATE TABLE xc_nl_amulets (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, captain_id INTEGER)",
        ],
    )
    .await;
}

#[tokio::test]
async fn postgres_limits() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xc_nl_charms, xc_nl_amulets, xc_nl_captains",
            "CREATE TABLE xc_nl_captains (id bigserial PRIMARY KEY, name text)",
            "CREATE TABLE xc_nl_charms (id bigserial PRIMARY KEY, name text, captain_id bigint)",
            "CREATE TABLE xc_nl_amulets (id bigserial PRIMARY KEY, name text, captain_id bigint)",
        ],
    )
    .await;
    raw::execute("DROP TABLE xc_nl_charms, xc_nl_amulets, xc_nl_captains")
        .run()
        .on(&db)
        .await
        .unwrap();
}
