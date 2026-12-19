//! Callback order and reads (D1925): `dependent: :destroy` children go before the owner's own
//! `before_destroy` callbacks (Rails declares the association first), a halt takes them back,
//! `destroy_hooks_before_dependents` puts the hooks first, `Draft::current` reads the value a write leaves
//! (set, else stored) and `first_or_initialize_with` builds the new row only when nothing matched.
//! SQLite always, Postgres when `ORM_PG_URL` is set (one test: the callbacks log into one list).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(s: &str) {
    LOG.lock().unwrap().push(s.to_owned());
}
fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[model(table_name = "xi_co_owners", callbacks)]
#[has_many(kids: Kid, dependent = delete)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
    pub qty: i32,
}

impl Callbacks for Owner {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_destroy(|row| {
                log(&format!("owner.bd:{}", row.name));
                if row.name == "locked" {
                    return Err(Error::aborted::<Self>(Op::Delete));
                }
                Ok(())
            })
            .before_save(|d| {
                // `current`: the value after the write, set or stored.
                let q = d.current(Owner::qty).unwrap_or(-1);
                let set = d.get(Owner::qty);
                log(&format!("owner.bs:current={q}:set={set:?}"));
                Ok(())
            });
    }
}

#[model(table_name = "xi_co_kids", callbacks)]
#[belongs_to(owner: Owner)]
pub struct Kid {
    pub id: Id<Kid>,
    pub owner_id: Id<Owner>,
    pub label: String,
}

impl Callbacks for Kid {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy(|row| {
            log(&format!("kid.bd:{}", row.label));
            Ok(())
        });
    }
}

#[model(table_name = "xi_co_hooked", callbacks)]
#[has_many(kids: HookedKid, foreign_key = hooked_id, dependent = delete)]
pub struct Hooked {
    pub id: Id<Hooked>,
    pub name: String,
}

impl Callbacks for Hooked {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.destroy_hooks_before_dependents().before_destroy(|_| {
            log("hooked.bd");
            Ok(())
        });
    }
}

#[model(table_name = "xi_co_hooked_kids", callbacks)]
#[belongs_to(hooked: Hooked)]
pub struct HookedKid {
    pub id: Id<HookedKid>,
    pub hooked_id: Id<Hooked>,
}

impl Callbacks for HookedKid {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy(|_| {
            log("hookedkid.bd");
            Ok(())
        });
    }
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let ok = Owner::new()
        .set(Owner::name, "ok")
        .set(Owner::qty, 5)
        .create()
        .on(db)
        .await?;
    Kid::new()
        .set(Kid::owner_id, ok.id)
        .set(Kid::label, "k1")
        .create()
        .on(db)
        .await?;
    Kid::new()
        .set(Kid::owner_id, ok.id)
        .set(Kid::label, "k2")
        .create()
        .on(db)
        .await?;
    let locked = Owner::new()
        .set(Owner::name, "locked")
        .set(Owner::qty, 1)
        .create()
        .on(db)
        .await?;
    Kid::new()
        .set(Kid::owner_id, locked.id)
        .set(Kid::label, "k3")
        .create()
        .on(db)
        .await?;
    take();

    // Dependents first, then the owner's hook.
    ok.destroy().on(db).await?;
    assert_eq!(take(), ["kid.bd:k1", "kid.bd:k2", "owner.bd:ok"]);

    // The halt of the owner's hook takes the children back (they were destroyed first).
    let refused = locked.clone().destroy().on(db).await;
    assert!(
        matches!(
            refused,
            Err(Error::Aborted { .. } | Error::NotDestroyed { .. })
        ),
        "{refused:?}"
    );
    assert_eq!(take(), ["kid.bd:k3", "owner.bd:locked"]);
    assert_eq!(Kid::query().count().on(db).await?, 1);

    // `Draft::current` reads set-or-stored, `get` only what is set.
    locked
        .change()
        .set(Owner::name, "renamed")
        .update()
        .on(db)
        .await?;
    assert_eq!(take(), ["owner.bs:current=1:set=None"]);
    Owner::find(locked.id)
        .on(db)
        .await?
        .change()
        .set(Owner::qty, 9)
        .update()
        .on(db)
        .await?;
    assert_eq!(take(), ["owner.bs:current=9:set=Some(9)"]);

    // `destroy_hooks_before_dependents`: the old order, hooks first.
    let h = Hooked::new().set(Hooked::name, "h").create().on(db).await?;
    HookedKid::new()
        .set(HookedKid::hooked_id, h.id)
        .create()
        .on(db)
        .await?;
    take();
    h.destroy().on(db).await?;
    assert_eq!(take(), ["hooked.bd", "hookedkid.bd"]);

    // first_or_initialize_with builds only when nothing matched.
    let built = Mutex::new(0);
    let found = Owner::filter(Owner::name.eq("renamed"))
        .first_or_initialize_with(|| {
            *built.lock().unwrap() += 1;
            Owner::new().set(Owner::name, "x").set(Owner::qty, 0)
        })
        .on(db)
        .await?;
    assert!(matches!(found, OrNew::Found(_)));
    assert_eq!(*built.lock().unwrap(), 0);
    let none = Owner::filter(Owner::name.eq("absent"))
        .first_or_initialize_with(|| {
            *built.lock().unwrap() += 1;
            Owner::new().set(Owner::name, "absent").set(Owner::qty, 0)
        })
        .on(db)
        .await?;
    assert!(matches!(none, OrNew::New(_)));
    assert_eq!(*built.lock().unwrap(), 1);
    Ok(())
}

#[tokio::test]
async fn both_dialects() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE xi_co_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, qty INTEGER NOT NULL)",
            "CREATE TABLE xi_co_kids (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL REFERENCES xi_co_owners(id), label TEXT NOT NULL)",
            "CREATE TABLE xi_co_hooked (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xi_co_hooked_kids (id INTEGER PRIMARY KEY AUTOINCREMENT, hooked_id INTEGER NOT NULL REFERENCES xi_co_hooked(id))",
        ],
    )
    .await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_callback_order: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_co_hooked_kids",
            "DROP TABLE IF EXISTS xi_co_hooked",
            "DROP TABLE IF EXISTS xi_co_kids",
            "DROP TABLE IF EXISTS xi_co_owners",
            "CREATE TABLE xi_co_owners (id bigserial PRIMARY KEY, name text NOT NULL, qty integer NOT NULL)",
            "CREATE TABLE xi_co_kids (id bigserial PRIMARY KEY, owner_id bigint NOT NULL REFERENCES xi_co_owners(id), label text NOT NULL)",
            "CREATE TABLE xi_co_hooked (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xi_co_hooked_kids (id bigserial PRIMARY KEY, hooked_id bigint NOT NULL REFERENCES xi_co_hooked(id))",
        ],
    )
    .await?;
    for table in [
        "xi_co_hooked_kids",
        "xi_co_hooked",
        "xi_co_kids",
        "xi_co_owners",
    ] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
