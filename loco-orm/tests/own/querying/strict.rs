//! What a lazily read row says of strict loading, and what its own reads answer.
use loco_orm::fixtures::{Fixture, Fixtures};

use super::*;

#[model(table_name = "crews")]
#[belongs_to(ship: Ship)]
#[has_many(parts: Part, through = ship, source = parts)]
#[has_one(yard: Yard, through = ship)]
pub struct Crew {
    pub id: Id<Crew>,
    pub ship_id: Option<Id<Ship>>,
}

#[model(table_name = "ships")]
#[belongs_to(yard: Yard)]
#[has_many(parts: Part)]
#[has_one(keel: Part)]
#[has_many(tools: Tool, through = parts, source = tools)]
pub struct Ship {
    pub id: Id<Ship>,
    pub yard_id: Id<Yard>,
}

#[model(table_name = "yards")]
#[has_many(ships: Ship)]
pub struct Yard {
    pub id: Id<Yard>,
}

#[model(table_name = "parts")]
#[belongs_to(ship: Ship)]
#[has_many(tools: Tool)]
pub struct Part {
    pub id: Id<Part>,
    pub ship_id: Id<Ship>,
    pub name: String,
}

#[model(table_name = "tools")]
#[belongs_to(part: Part)]
pub struct Tool {
    pub id: Id<Tool>,
    pub part_id: Id<Part>,
}

/// `ships`, its rows declared in the mode.
#[model(
    table_name = "ships",
    strict_loading_by_default,
    strict_loading_mode = "n_plus_one_only"
)]
#[belongs_to(yard: Yard)]
#[has_many(parts: Part, foreign_key = ship_id)]
pub struct Watched {
    pub id: Id<Watched>,
    pub yard_id: Id<Yard>,
}

/// `ships` with the mode alone, and one that is strict in every mode.
#[model(table_name = "ships", strict_loading_mode = "n_plus_one_only")]
#[has_many(parts: Part, foreign_key = ship_id)]
pub struct ModeOnly {
    pub id: Id<ModeOnly>,
    pub yard_id: Id<Yard>,
}

/// One yard with one ship of two parts, each with a tool, and two crews: the first has the ship, the second none.
async fn fleet(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        for sql in [
            &format!("CREATE TABLE crews (id {key}, ship_id bigint)"),
            &format!("CREATE TABLE ships (id {key}, yard_id bigint NOT NULL)"),
            &format!("CREATE TABLE yards (id {key})"),
            &format!("CREATE TABLE parts (id {key}, ship_id bigint NOT NULL, name text NOT NULL)"),
            &format!("CREATE TABLE tools (id {key}, part_id bigint NOT NULL)"),
            "INSERT INTO yards (id) VALUES (1)",
            "INSERT INTO ships (yard_id) VALUES (1)",
            "INSERT INTO parts (ship_id, name) VALUES (1, 'Keel'), (1, 'Mast')",
            "INSERT INTO tools (part_id) VALUES (1), (2)",
            "INSERT INTO crews (ship_id) VALUES (1), (NULL)",
        ] {
            run(&db, sql).await;
        }
        out.push(db);
    }
    out
}

/// The read is refused, naming the model and the association.
macro_rules! refused {
    ($read:expr, $model:literal, $association:literal) => {{
        let error = $read.await.err().unwrap();
        assert!(
            matches!(
                &error,
                Error::StrictLoading {
                    model: $model,
                    association: $association,
                    ..
                }
            ),
            "{error:?}"
        );
    }};
}

/// Rails `strict_loading_test.rb:80`: the ship itself is not strict, the parts read through it are.
#[tokio::test]
async fn the_mode_goes_on_through_a_single_row() {
    for db in fleet("own_st_chain").await {
        let db = &db;
        let crew = Crew::find(1)
            .on(db)
            .await
            .unwrap()
            .strict_loading_n_plus_one();
        let ship = crew.related(Crew::ship).sole().on(db).await.unwrap();
        assert!(!ship.is_strict_loading());
        assert!(ship.is_strict_loading_n_plus_one_only());
        assert!(!ship.is_strict_loading_all());
        let parts = ship
            .related(Ship::parts)
            .order(Part::id)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(parts.len(), 2);
        assert!(parts.iter().all(LoadedPart::is_strict_loading));
        assert!(parts.iter().all(LoadedPart::is_strict_loading_all));
        refused!(parts[0].related(Part::tools).all().on(db), "Part", "tools");

        // Any number of single rows down, by `has_one` and `through` too.
        let yard = ship.related(Ship::yard).sole().on(db).await.unwrap();
        assert!(!yard.is_strict_loading() && yard.is_strict_loading_n_plus_one_only());
        let ships = yard.related(Yard::ships).all().on(db).await.unwrap();
        assert!(ships[0].is_strict_loading());
        let yard = crew
            .related(Crew::yard)
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap();
        assert!(!yard.is_strict_loading() && yard.is_strict_loading_n_plus_one_only());
        assert!(yard.related(Yard::ships).all().on(db).await.unwrap()[0].is_strict_loading());
        let keel = ship
            .related(Ship::keel)
            .order(Part::id)
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap();
        assert!(!keel.is_strict_loading());
        assert!(keel.related(Part::tools).all().on(db).await.unwrap()[0].is_strict_loading());

        // `through` and unscoped reads, and a row read again.
        assert!(crew.related(Crew::parts).all().on(db).await.unwrap()[0].is_strict_loading());
        assert!(ship
            .related_through(Ship::tools)
            .all()
            .on(db)
            .await
            .unwrap()[0]
            .is_strict_loading());
        let ship = crew
            .related_unscoped(Crew::ship)
            .sole()
            .on(db)
            .await
            .unwrap();
        assert!(ship
            .related_unscoped(Ship::parts)
            .all()
            .on(db)
            .await
            .unwrap()[0]
            .is_strict_loading());
        let ship = ship.reload().on(db).await.unwrap();
        assert!(!ship.is_strict_loading() && ship.is_strict_loading_n_plus_one_only());
        assert!(ship.related(Ship::parts).all().on(db).await.unwrap()[0].is_strict_loading());
    }
}

/// One row read through a collection is as strict as the list; the crew's ship keeps the mode when frozen.
#[tokio::test]
async fn every_read_of_a_collection_is_strict() {
    for db in fleet("own_st_rows").await {
        let db = &db;
        let ship = Ship::find(1)
            .on(db)
            .await
            .unwrap()
            .strict_loading_n_plus_one();
        let parts = || ship.related(Ship::parts);
        assert!(parts()
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap()
            .is_strict_loading());
        assert!(parts()
            .last()
            .on(db)
            .await
            .unwrap()
            .unwrap()
            .is_strict_loading());
        assert!(parts()
            .take()
            .on(db)
            .await
            .unwrap()
            .unwrap()
            .is_strict_loading());
        assert!(parts().find(1).on(db).await.unwrap().is_strict_loading());
        assert!(parts()
            .filter(Part::name.eq("Mast"))
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap()
            .is_strict_loading());
        let part = parts().first().on(db).await.unwrap().unwrap();
        refused!(part.related(Part::tools).all().on(db), "Part", "tools");
        let part = part.reload().on(db).await.unwrap();
        assert!(part.is_strict_loading());

        // What the same query includes is not marked, and `strict_loading_off` lifts the mark.
        let parts = parts().includes(Part::tools).all().on(db).await.unwrap();
        assert!(parts[0].is_strict_loading());
        assert!(!parts[0].tools()[0].is_strict_loading());
        let loose = ship
            .related(Ship::parts)
            .strict_loading_off()
            .all()
            .on(db)
            .await
            .unwrap();
        assert!(!loose[0].is_strict_loading());
    }
}

/// A model declared in the mode reads as a record put in it, its loaded rows too.
#[tokio::test]
async fn a_model_declared_in_the_mode_hands_it_on() {
    for db in fleet("own_st_declared").await {
        let db = &db;
        let ship = Watched::find(1).on(db).await.unwrap();
        assert!(ship.is_strict_loading() && ship.is_strict_loading_n_plus_one_only());
        let yard = ship.related(Watched::yard).sole().on(db).await.unwrap();
        assert!(!yard.is_strict_loading() && yard.is_strict_loading_n_plus_one_only());
        assert!(yard.related(Yard::ships).all().on(db).await.unwrap()[0].is_strict_loading());
        assert!(ship
            .related_unscoped(Watched::parts)
            .all()
            .on(db)
            .await
            .unwrap()[0]
            .is_strict_loading());
        let ships = Watched::query()
            .includes(Watched::yard)
            .all()
            .on(db)
            .await
            .unwrap();
        assert!(ships[0].is_strict_loading() && ships[0].is_strict_loading_n_plus_one_only());
        assert!(!ships[0].yard().is_strict_loading_n_plus_one_only());
        assert!(
            ships[0].related(Watched::parts).all().on(db).await.unwrap()[0].is_strict_loading()
        );
    }
}

/// Rails `BelongsToAssociation#find_target?`: without a key there is nothing to read, and nothing to refuse.
#[tokio::test]
async fn a_strict_row_may_read_a_parent_it_does_not_have() {
    for db in fleet("own_st_null").await {
        let db = &db;
        let crews = Crew::query()
            .strict_loading()
            .order(Crew::id)
            .all()
            .on(db)
            .await
            .unwrap();
        refused!(crews[0].related(Crew::ship).first().on(db), "Crew", "ship");
        assert!(crews[1]
            .related(Crew::ship)
            .first()
            .on(db)
            .await
            .unwrap()
            .is_none());
        // `HasManyThroughAssociation#find_target` answers the empty list before it looks at the mark.
        refused!(crews[0].related(Crew::parts).all().on(db), "Crew", "parts");
        assert!(crews[1]
            .related(Crew::parts)
            .all()
            .on(db)
            .await
            .unwrap()
            .is_empty());
    }
}

/// Rails overrides `find_target?` for `belongs_to` alone: a `has_one` without a key to follow is refused.
#[tokio::test]
async fn a_strict_row_may_not_read_a_has_one_through_a_missing_parent() {
    for db in fleet("own_st_null_one").await {
        let db = &db;
        let crew = Crew::find(2).on(db).await.unwrap();
        assert!(crew
            .related(Crew::yard)
            .first()
            .on(db)
            .await
            .unwrap()
            .is_none());
        let crew = crew.strict_loading();
        refused!(crew.related(Crew::yard).first().on(db), "Crew", "yard");
    }
}

/// The reads of `assoc(..)` are lazy reads as `related(..)`'s are; what Rails writes without loading the target
/// is allowed.
#[tokio::test]
async fn an_association_of_a_strict_row_is_not_read() {
    for db in fleet("own_st_assoc").await {
        let db = &db;
        let ship = Ship::find(1).on(db).await.unwrap();
        assert_eq!(
            ship.assoc(Ship::parts).load().on(db).await.unwrap().len(),
            2
        );
        let ship = ship.strict_loading();
        let parts = ship.assoc(Ship::parts);
        refused!(parts.query().all().on(db), "Ship", "parts");
        refused!(parts.load().on(db), "Ship", "parts");
        refused!(parts.collection().reload().on(db), "Ship", "parts");
        refused!(parts.collection().load().on(db), "Ship", "parts");
        refused!(parts.collection().nth(0).on(db), "Ship", "parts");
        refused!(parts.collection().take(1).on(db), "Ship", "parts");
        refused!(parts.collection().last_entry().on(db), "Ship", "parts");
        refused!(parts.destroy_all().on(db), "Ship", "parts");
        let tools = ship.assoc(Ship::tools);
        refused!(tools.load().on(db), "Ship", "tools");
        let keel = ship.assoc(Ship::keel);
        refused!(keel.reload().on(db), "Ship", "keel");
        let new = || {
            Part::new()
                .set(Part::ship_id, Id::new(1))
                .set(Part::name, "New")
        };
        refused!(keel.create(new()).on(db), "Ship", "keel");
        refused!(keel.set_new(new()).on(db), "Ship", "keel");
        refused!(keel.clear().on(db), "Ship", "keel");
        let part = Part::find(1).on(db).await.unwrap();
        refused!(keel.set(&part).on(db), "Ship", "keel");
        refused!(ship.assoc(Ship::yard).reload().on(db), "Ship", "yard");
        assert_eq!(Part::query().count().on(db).await.unwrap(), 2);

        // Rails counts, asks and adds without loading, and lets a replacement load.
        assert_eq!(parts.size().on(db).await.unwrap(), 2);
        assert_eq!(parts.ids().on(db).await.unwrap().len(), 2);
        assert!(parts.contains(&part).on(db).await.unwrap());
        parts.create(new()).on(db).await.unwrap();
        let all = Part::query().all().on(db).await.unwrap();
        let kept = parts.replace(&all).on(db).await.unwrap();
        assert_eq!(kept.len(), 3);
        let yard = Yard::find(1).on(db).await.unwrap();
        ship.assoc(Ship::yard).set(&yard).on(db).await.unwrap();

        // The mark of the row decides, as for `related`.
        let loose = ship.strict_loading_off();
        assert_eq!(
            loose.assoc(Ship::parts).load().on(db).await.unwrap().len(),
            3
        );
        let ship = loose.into_model().strict_loading_n_plus_one();
        assert_eq!(
            ship.assoc(Ship::parts).load().on(db).await.unwrap().len(),
            3
        );
    }
}

/// `yards`, never strict.
#[model(table_name = "yards", strict_loading_by_default = false)]
#[has_many(ships: Ship, foreign_key = yard_id)]
pub struct Easy {
    pub id: Id<Easy>,
}

/// `yards`, always strict.
#[model(table_name = "yards", strict_loading_by_default = true)]
#[has_many(ships: Ship, foreign_key = yard_id)]
pub struct Guarded {
    pub id: Id<Guarded>,
}

/// What a model says wins over the process-wide default; a model that says nothing follows it.
#[tokio::test]
async fn the_models_own_setting_wins_over_the_default() {
    if !support::alone("OWN_STRICT_DEFAULT", "1") {
        return;
    }
    for db in fleet("own_st_default").await {
        let db = &db;
        assert!(!Yard::find(1).on(db).await.unwrap().is_strict_loading());
        assert!(!Easy::find(1).on(db).await.unwrap().is_strict_loading());
        assert!(Guarded::find(1).on(db).await.unwrap().is_strict_loading());

        loco_orm::load::set_strict_loading_by_default(true);
        let yard = Yard::find(1).on(db).await.unwrap();
        assert!(yard.is_strict_loading());
        refused!(yard.related(Yard::ships).all().on(db), "Yard", "ships");
        let guarded = Guarded::find(1).on(db).await.unwrap();
        refused!(
            guarded.related(Guarded::ships).all().on(db),
            "Guarded",
            "ships"
        );

        let easy = Easy::find(1).on(db).await.unwrap();
        assert!(!easy.is_strict_loading());
        assert_eq!(
            easy.related(Easy::ships).all().on(db).await.unwrap().len(),
            1
        );
        assert_eq!(
            easy.related_unscoped(Easy::ships)
                .all()
                .on(db)
                .await
                .unwrap()
                .len(),
            1
        );
        let row = Easy::query()
            .readonly()
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            row.related(Easy::ships).all().on(db).await.unwrap().len(),
            1
        );
        let loaded = Easy::query()
            .includes(Easy::ships)
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap();
        assert!(!loaded.is_strict_loading());
        assert_eq!(
            loaded
                .related(Easy::ships)
                .all()
                .on(db)
                .await
                .unwrap()
                .len(),
            1
        );
        loco_orm::load::set_strict_loading_by_default(false);
    }
}

loco_orm::fixture_accessors! {
    struct Seeds { guarded: Guarded, watched: Watched, yards: Yard }
}

/// Rails `FixtureSet#find` turns strict loading off for the record it hands out.
#[tokio::test]
async fn a_fixtures_record_is_not_strict() {
    for db in fleet("own_st_fixture").await {
        let db = &db;
        let fixtures = Fixtures::new()
            .table::<Guarded>("one: { id: 1 }")
            .unwrap()
            .table::<Watched>("one: { id: 1, yard_id: 1 }")
            .unwrap();
        let yard = Guarded::fixture(&fixtures, "one").on(db).await.unwrap();
        assert!(!yard.is_strict_loading() && yard.is_strict_loading_all());
        assert_eq!(
            yard.related(Guarded::ships)
                .all()
                .on(db)
                .await
                .unwrap()
                .len(),
            1
        );
        let yard = yard.reload().on(db).await.unwrap();
        assert!(!yard.is_strict_loading());
        assert_eq!(
            yard.related(Guarded::ships)
                .all()
                .on(db)
                .await
                .unwrap()
                .len(),
            1
        );
        assert!(Guarded::find(yard.id)
            .on(db)
            .await
            .unwrap()
            .is_strict_loading());

        // The other ways to a fixture's record.
        assert!(!fixtures
            .get::<<Guarded as loco_orm::Model>::OfFixture>("one")
            .on(db)
            .await
            .unwrap()
            .is_strict_loading());
        assert!(!fixtures
            .all::<<Guarded as loco_orm::Model>::OfFixture>()
            .on(db)
            .await
            .unwrap()[0]
            .is_strict_loading());
        let seeds = Seeds::new(fixtures);
        assert!(!seeds
            .guarded("one")
            .on(db)
            .await
            .unwrap()
            .is_strict_loading());

        // The mode stays.
        let ship = seeds.watched("one").on(db).await.unwrap();
        assert!(!ship.is_strict_loading() && ship.is_strict_loading_n_plus_one_only());
        assert!(ship.related(Watched::parts).all().on(db).await.unwrap()[0].is_strict_loading());

        // Any other model comes back as itself.
        let fixtures = Fixtures::new().table::<Yard>("one: { id: 1 }").unwrap();
        let _: Yard = Yard::fixture(&fixtures, "one").on(db).await.unwrap();
    }
}

/// Rails `strict_loading_mode` without `strict_loading_by_default`: the record is not strict, the rows it reads are.
#[tokio::test]
async fn the_mode_alone_marks_only_what_is_read() {
    for db in fleet("own_st_mode").await {
        let db = &db;
        let ship = ModeOnly::find(1).on(db).await.unwrap();
        assert!(!ship.is_strict_loading());
        assert!(ship.is_strict_loading_n_plus_one_only() && !ship.is_strict_loading_all());
        let parts = ship.related(ModeOnly::parts).all().on(db).await.unwrap();
        assert_eq!(parts.len(), 2);
        assert!(parts.iter().all(|part| part.is_strict_loading()));
        refused!(parts[0].related(Part::tools).all().on(db), "Part", "tools");
    }
}

/// A new record says what its model declares, and equals the stored record that has its key.
#[tokio::test]
async fn a_new_record_answers_for_its_model() {
    use loco_orm::NewRow as _;
    for db in fleet("own_st_new").await {
        let db = &db;
        let new = Watched::new().unsaved(db).await.unwrap();
        assert!(new.is_strict_loading() && new.is_strict_loading_n_plus_one_only());
        let new = ModeOnly::new().unsaved(db).await.unwrap();
        assert!(!new.is_strict_loading() && new.is_strict_loading_n_plus_one_only());
        let new = Yard::new().unsaved(db).await.unwrap();
        assert!(!new.is_strict_loading() && new.is_strict_loading_all());
        let yard = Yard::find(1).on(db).await.unwrap();
        assert_ne!(new, yard);
        let same = Yard::new()
            .set(Yard::id, Id::new(1))
            .unsaved(db)
            .await
            .unwrap();
        assert_eq!(same, yard);
        let other = Yard::new()
            .set(Yard::id, Id::new(2))
            .unsaved(db)
            .await
            .unwrap();
        assert_ne!(other, yard);
    }
}
