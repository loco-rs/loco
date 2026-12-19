//! `destroyed_by_association` (D1841): the owner's own `dependent: :destroy` and a `has_one` removal
//! set it; a `has_many` collection `destroy`, `destroy_all`, `replace` or `clear` does not (Rails
//! `has_many_association.rb` `handle_dependency` sets it, `delete_records` does not). SQLite, then
//! Postgres when `ORM_PG_URL` is set (one test: the hooks log into one process-wide list).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[model(table_name = "xi_dba_owners")]
#[has_many(kids: Kid, dependent = delete)]
#[has_one(badge: Badge, dependent = delete)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table_name = "xi_dba_kids", callbacks)]
#[belongs_to(owner: Owner)]
pub struct Kid {
    pub id: Id<Kid>,
    pub owner_id: Id<Owner>,
    pub name: String,
}

impl Callbacks for Kid {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|row, by| {
            LOG.lock().unwrap().push(format!("kid:{}:{by}", row.name));
            Ok(())
        });
    }
}

#[model(table_name = "xi_dba_badges", callbacks)]
#[belongs_to(owner: Owner)]
pub struct Badge {
    pub id: Id<Badge>,
    pub owner_id: Id<Owner>,
    pub title: String,
}

impl Callbacks for Badge {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|row, by| {
            LOG.lock()
                .unwrap()
                .push(format!("badge:{}:{by}", row.title));
            Ok(())
        });
    }
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let owner = Owner::new().set(Owner::name, "O").create().on(db).await?;
    let kids = owner.assoc(Owner::kids);
    let make = async |names: &[&str]| -> Result<Vec<Kid>> {
        let mut out = Vec::new();
        for n in names {
            out.push(
                Kid::new()
                    .set(Kid::owner_id, owner.id)
                    .set(Kid::name, *n)
                    .create()
                    .on(db)
                    .await?,
            );
        }
        Ok(out)
    };

    // The collection operations are not "by association".
    let made = make(&["a", "b", "c", "d"]).await?;
    kids.destroy(&made[0]).on(db).await?;
    assert_eq!(take(), ["kid:a:false"]);
    kids.destroy_many(&made[1..2]).on(db).await?;
    assert_eq!(take(), ["kid:b:false"]);
    kids.replace_with(&[], [Kid::new().set(Kid::name, "e")])
        .on(db)
        .await?;
    assert_eq!(take(), ["kid:c:false", "kid:d:false"]);
    kids.destroy_all().on(db).await?;
    assert_eq!(take(), ["kid:e:false"]);

    // The owner's own destroy is.
    make(&["f", "g"]).await?;
    owner
        .assoc(Owner::badge)
        .create(Badge::new().set(Badge::title, "tin"))
        .on(db)
        .await?;
    // A has_one replacement is by association too.
    owner
        .assoc(Owner::badge)
        .set_new(Badge::new().set(Badge::title, "tungsten"))
        .on(db)
        .await?;
    assert_eq!(take(), ["badge:tin:true"]);
    owner.destroy().on(db).await?;
    assert_eq!(take(), ["kid:f:true", "kid:g:true", "badge:tungsten:true"]);
    Ok(())
}

#[tokio::test]
async fn both_dialects() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE xi_dba_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xi_dba_kids (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL REFERENCES xi_dba_owners(id), name TEXT NOT NULL)",
            "CREATE TABLE xi_dba_badges (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL REFERENCES xi_dba_owners(id), title TEXT NOT NULL)",
        ],
    )
    .await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_destroyed_by_assoc: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_dba_badges",
            "DROP TABLE IF EXISTS xi_dba_kids",
            "DROP TABLE IF EXISTS xi_dba_owners",
            "CREATE TABLE xi_dba_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xi_dba_kids (id bigserial PRIMARY KEY, owner_id bigint NOT NULL REFERENCES xi_dba_owners(id), name text NOT NULL)",
            "CREATE TABLE xi_dba_badges (id bigserial PRIMARY KEY, owner_id bigint NOT NULL REFERENCES xi_dba_owners(id), title text NOT NULL)",
        ],
    )
    .await?;
    for table in ["xi_dba_badges", "xi_dba_kids", "xi_dba_owners"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
