//! `after_rollback` runs for a write whose statement ran and was taken back, and for no other, as
//! in Rails: an `INSERT` or `UPDATE` that failed, a halted destroy, or a parent whose own
//! `DELETE` failed after its dependents went, run none. `SQLite`, and Postgres when `ORM_PG_URL` is set.

use std::sync::{LazyLock, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, Db, Dialect, Error, Op};

static SEEN: LazyLock<Mutex<Vec<String>>> = LazyLock::new(Mutex::default);

fn note(db_name: &str, what: String) {
    SEEN.lock().unwrap().push(format!("{db_name}:{what}"));
}

/// What ran for the titles of one database, in order.
fn take(prefix: &str) -> Vec<String> {
    let mut seen = SEEN.lock().unwrap();
    let (mine, rest) = seen
        .drain(..)
        .partition::<Vec<_>, _>(|s| s.starts_with(prefix));
    *seen = rest;
    mine.iter()
        .map(|s| s[prefix.len() + 1..].to_string())
        .collect()
}

#[model(table_name = "rbk_owners", callbacks)]
#[has_many(parts: RbkPart, foreign_key = owner_id, dependent = delete)]
pub struct RbkOwner {
    pub id: Id<RbkOwner>,
    pub place: String,
    pub title: String,
    pub n: i32,
}

impl Callbacks for RbkOwner {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_destroy(|o| {
                if o.title == "halts" {
                    return Err(Error::Configuration("halted".into()));
                }
                Ok(())
            })
            .after_destroy(|o| {
                if o.title == "fails after" {
                    return Err(Error::Configuration("after".into()));
                }
                Ok(())
            });
    }
    fn after_commit(&self, op: Op) {
        note(&self.place, format!("owner commit {op:?}"));
    }
    fn after_rollback(&self, op: Op) {
        note(&self.place, format!("owner rollback {op:?}"));
    }
}

#[model(table_name = "rbk_parts", callbacks)]
#[belongs_to(owner: RbkOwner, foreign_key = owner_id)]
pub struct RbkPart {
    pub id: Id<RbkPart>,
    pub place: String,
    pub owner_id: Id<RbkOwner>,
}

impl Callbacks for RbkPart {
    fn after_rollback(&self, op: Op) {
        note(&self.place, format!("part rollback {op:?}"));
    }
}

async fn owner(db: &Db, place: &str, title: &str) -> RbkOwner {
    let owner = RbkOwner::new()
        .set(RbkOwner::place, place)
        .set(RbkOwner::title, title)
        .set(RbkOwner::n, 0)
        .create()
        .on(db)
        .await
        .unwrap();
    RbkPart::new()
        .set(RbkPart::place, place)
        .set(RbkPart::owner_id, owner.id)
        .create()
        .on(db)
        .await
        .unwrap();
    take(place);
    owner
}

async fn run(db: &Db) {
    let (place, key, refuse) = match db.dialect() {
        Dialect::Postgres => (
            "pg",
            "bigserial PRIMARY KEY",
            vec![
                "CREATE FUNCTION rbk_no() RETURNS trigger AS $$ BEGIN IF OLD.title = 'stays' THEN \
                 RAISE EXCEPTION 'no'; END IF; RETURN OLD; END $$ LANGUAGE plpgsql",
                "CREATE TRIGGER rbk_no BEFORE DELETE ON rbk_owners FOR EACH ROW \
                 EXECUTE FUNCTION rbk_no()",
            ],
        ),
        _ => (
            "lite",
            "INTEGER PRIMARY KEY",
            vec![
                "CREATE TRIGGER rbk_no BEFORE DELETE ON rbk_owners WHEN OLD.title = 'stays' \
                 BEGIN SELECT RAISE(ABORT, 'no'); END",
            ],
        ),
    };
    let tables = [
        format!(
            "CREATE TABLE rbk_owners (id {key}, place text NOT NULL, title text NOT NULL UNIQUE, \
             n integer NOT NULL)"
        ),
        format!("CREATE TABLE rbk_parts (id {key}, place text NOT NULL, owner_id bigint NOT NULL)"),
    ];
    for sql in tables.iter().map(String::as_str).chain(refuse) {
        raw::execute(sql).run().on(db).await.unwrap();
    }

    // The statement failed.
    let taken = owner(db, place, "taken").await;
    let new = RbkOwner::new()
        .set(RbkOwner::place, place)
        .set(RbkOwner::title, "taken")
        .set(RbkOwner::n, 0);
    assert!(new.create().on(db).await.is_err());
    let other = owner(db, place, "other").await;
    let renamed = other.change().set(RbkOwner::title, "taken").update();
    assert!(renamed.on(db).await.is_err());
    assert_eq!(take(place), Vec::<String>::new());

    // The parts went and came back; the owner was never deleted.
    for title in ["halts", "stays"] {
        let kept = owner(db, place, title).await;
        assert!(kept.clone().destroy().on(db).await.is_err());
        assert_eq!(take(place), ["part rollback Delete"], "{title}");

        // Not the end of a transaction that goes on, either: an earlier write keeps its own callback.
        db.transaction(async |tx| {
            let kept = kept.change().set(RbkOwner::n, 1).update().on(tx).await?;
            assert!(kept.destroy().on(tx).await.is_err());
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
        let mut ran = take(place);
        ran.retain(|s| s.starts_with("owner"));
        assert_eq!(ran, ["owner commit Update"], "{title}");
    }

    // Deleted, then taken back.
    let gone = owner(db, place, "fails after").await;
    assert!(gone.destroy().on(db).await.is_err());
    assert_eq!(
        take(place),
        ["owner rollback Delete", "part rollback Delete"]
    );
    taken.destroy().on(db).await.unwrap();
    assert_eq!(take(place), ["owner commit Delete"]);
}

#[tokio::test]
async fn only_a_write_that_ran_is_rolled_back() {
    run(&super::common::sqlite().await).await;
    if let Some(db) = super::common::pg("rollback_callbacks").await {
        run(&db).await;
    }
}
