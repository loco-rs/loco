//! A `has_one` record that its rules keep from being saved, when it leaves its owner or is assigned to it.
use loco_orm::write::tracked::Tracked;
use loco_orm::Error;

use super::*;

#[model(table_name = "own_captains")]
#[has_one(ship: Vessel, foreign_key = captain_id)]
pub struct Captain {
    pub id: Id<Captain>,
    pub name: String,
}

#[model(table_name = "own_vessels")]
pub struct Vessel {
    pub id: Id<Vessel>,
    pub captain_id: Option<Id<Captain>>,
    #[validate(presence)]
    pub name: Option<String>,
}

/// The assignment fails for the ship that leaves (`existing`) or the one that comes, and says why.
#[track_caller]
fn refused<T>(result: Result<T>, leaves: bool) {
    match result.err() {
        Some(error @ Error::HasOneNotSaved { existing, .. }) if existing == leaves => {
            let errors = error.validation().unwrap();
            assert!(!errors.on(Vessel::name).is_empty(), "{errors:?}");
        }
        other => panic!("{other:?}"),
    }
}

async fn ships(captain: &Captain, db: &Db) -> Vec<Id<Vessel>> {
    let ships = Vessel::filter(Vessel::captain_id.eq(captain.id)).order(Vessel::id);
    let ships = ships.all().on(db).await.unwrap();
    ships.into_iter().map(|ship| ship.id).collect()
}

#[tokio::test]
async fn a_has_one_record_that_cannot_be_saved_is_refused() {
    for options in targets("own_qb_replaced").await {
        let db = Db::connect_with(options).await.unwrap();
        let key = match db.dialect() {
            Dialect::Postgres => "bigserial PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        for table in [
            format!("CREATE TABLE own_captains (id {key}, name text NOT NULL)"),
            format!("CREATE TABLE own_vessels (id {key}, captain_id bigint, name text)"),
        ] {
            run(&db, &table).await;
        }
        let named = |name: &str| Vessel::new().set(Vessel::name, name);
        let captain = Captain::new().set(Captain::name, "Jack").create();
        let captain = captain.on(&db).await.unwrap();
        let ship = captain.assoc(Captain::ship);
        let other = named("Interceptor").create().on(&db).await.unwrap();
        let mut old = ship.create(named("Pearl")).on(&db).await.unwrap();
        let all = Vessel::query().count().on(&db).await.unwrap();

        // The ship that comes.
        let mut nameless = other.clone();
        nameless.name = None;
        let mut tracked = Tracked::new(other.clone());
        tracked.name = None;
        refused(ship.set_new(Vessel::new()).on(&db).await, false);
        refused(ship.set(&nameless).on(&db).await, false);
        refused(ship.set_over(Some(&old), &nameless).on(&db).await, false);
        refused(ship.set_tracked(&mut tracked).on(&db).await, false);
        assert_eq!(ships(&captain, &db).await, [old.id]);

        // The ship that leaves, first as the captain holds it and then as it is stored.
        old.name = None;
        refused(ship.set_over(Some(&old), &other).on(&db).await, true);
        refused(ship.clear_over(Some(&old)).on(&db).await, true);
        let nameless = old
            .change()
            .skip_validation()
            .set(Vessel::name, None::<String>);
        nameless.update_columns().on(&db).await.unwrap();
        refused(ship.set(&other).on(&db).await, true);
        refused(ship.set_new(named("Dauntless")).on(&db).await, true);
        refused(ship.build_replacing(named("Dauntless")).on(&db).await, true);
        refused(ship.create(named("Dauntless")).on(&db).await, true);
        refused(ship.clear().on(&db).await, true);
        assert_eq!(ships(&captain, &db).await, [old.id]);
        assert_eq!(Vessel::query().count().on(&db).await.unwrap(), all);

        // One that can be saved leaves, also when the new one of a `create` cannot.
        let named = old.change().set(Vessel::name, "Pearl");
        named.update_columns().on(&db).await.unwrap();
        let made = ship.create(Vessel::new()).on(&db).await;
        assert!(matches!(made, Err(Error::Validation(_))), "{made:?}");
        assert!(ships(&captain, &db).await.is_empty());
        db.close().await;
    }
}
