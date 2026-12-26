//! `size(..)` and `presence` of a `has_many`, on every save of the owner.
use loco_orm::error::ErrorKind;
use loco_orm::validate::{Context, Holding};
use loco_orm::Graph;

use super::*;

#[model(table_name = "teams")]
#[has_many(players: Player, foreign_key = team_id, size(min = 1, max = 2))]
#[has_many(coaches: Coach, foreign_key = team_id)]
pub struct Team {
    pub id: Id<Team>,
    pub name: String,
}

/// `teams`, its rule written as `presence`.
#[model(table_name = "teams")]
#[has_many(players: Player, foreign_key = team_id, presence)]
pub struct Squad {
    pub id: Id<Squad>,
    pub name: String,
}

#[model(table_name = "players")]
pub struct Player {
    pub id: Id<Player>,
    pub team_id: Option<i64>,
    pub name: String,
}

#[model(table_name = "coaches")]
pub struct Coach {
    pub id: Id<Coach>,
    pub team_id: Option<i64>,
}

/// Three teams: `Full` of two players, `Empty` of none, and `Crowd` of three.
async fn teams(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        for sql in [
            &format!("CREATE TABLE teams (id {key}, name text NOT NULL)"),
            &format!("CREATE TABLE players (id {key}, team_id bigint, name text NOT NULL)"),
            &format!("CREATE TABLE coaches (id {key}, team_id bigint)"),
            "INSERT INTO teams (name) VALUES ('Full'), ('Empty'), ('Crowd')",
            "INSERT INTO players (team_id, name) VALUES (1, 'a'), (1, 'b'), (3, 'c'), (3, 'd'), (3, 'e')",
        ] {
            run(&db, sql).await;
        }
        out.push(db);
    }
    out
}

/// What a write was refused with, empty when it was not.
fn refused<T>(written: Result<T>) -> String {
    match written {
        Ok(_) => String::new(),
        Err(refused @ Error::Validation(_)) => {
            let text = refused.to_string();
            text.trim_start_matches("Validation failed: ").to_owned()
        }
        Err(other) => panic!("{other:?}"),
    }
}

const SHORT: &str = "Players is too short (minimum is 1 character)";
const LONG: &str = "Players is too long (maximum is 2 characters)";
const BLANK: &str = "Players can't be blank";

fn player(name: &str) -> loco_orm::Build<Player> {
    Player::new().set(Player::name, name)
}

/// Rails `Team.create(name: ..)` under `validates_size_of :players, minimum: 1`.
#[tokio::test]
async fn an_owner_without_children_is_not_created() {
    for db in teams("own_qz_create").await {
        let db = &db;
        let team = || Team::new().set(Team::name, "New");
        assert_eq!(refused(team().create().on(db).await), SHORT);
        assert_eq!(refused(Graph::create(team()).save().on(db).await), SHORT);
        assert_eq!(refused(team().validate_with().on(db).await), SHORT);
        let checked = Graph::create(team()).validate().unwrap_err();
        let kinds: Vec<_> = checked.kinds_on_relation(Team::players).collect();
        assert_eq!(kinds, [&ErrorKind::TooShort { count: 1 }]);
        // Another relation's child is not a player.
        let coached = Graph::create(team()).has_many(Team::coaches, Coach::new());
        assert_eq!(refused(coached.save().on(db).await), SHORT);
        assert_eq!(Team::query().count().on(db).await.unwrap(), 3);

        let played = Graph::create(team()).has_many(Team::players, player("x"));
        played.save().on(db).await.unwrap();
        team().skip_validation().create().on(db).await.unwrap();
        assert_eq!(Team::query().count().on(db).await.unwrap(), 5);
    }
}

/// Rails validates the owner on every save, and the length is that of the stored association.
#[tokio::test]
async fn an_update_counts_the_children_that_are_stored() {
    for db in teams("own_qz_update").await {
        let db = &db;
        for (id, expected) in [(1, ""), (2, SHORT), (3, LONG)] {
            let team = Team::find(id).on(db).await.unwrap();
            assert_eq!(refused(team.valid().on(db).await), expected);
            let renamed = team.change().set(Team::name, "Renamed").update();
            assert_eq!(refused(renamed.on(db).await), expected);
            let changes = team.change().set(Team::name, "Again");
            assert_eq!(
                refused(Graph::update(changes).save().on(db).await),
                expected
            );
            let changes = team.change().set(Team::name, "Coached");
            let coached = Graph::update(changes).has_many(Team::coaches, Coach::new());
            assert_eq!(refused(coached.save().on(db).await), expected);
        }
        // A child that comes with the update counts; so does one that leaves with it.
        let empty = Team::find(2).on(db).await.unwrap();
        let filled = Graph::update(empty.change().set(Team::name, "Filled"));
        let filled = filled.has_many(Team::players, player("y"));
        filled.save().on(db).await.unwrap();

        let squad = Squad::find(1).on(db).await.unwrap();
        let renamed = squad.change().set(Squad::name, "Squad").update();
        renamed.on(db).await.unwrap();
        run(db, "DELETE FROM players").await;
        let squad = Squad::find(1).on(db).await.unwrap();
        let renamed = squad.change().set(Squad::name, "None left").update();
        assert_eq!(refused(renamed.on(db).await), BLANK);
        let forced = squad.change().set(Squad::name, "Forced").skip_validation();
        forced.update().on(db).await.unwrap();
    }
}

/// A new record is validated for `:create`, a stored one for `:update`.
#[tokio::test]
async fn children_checked_in_the_context_of_a_save() {
    for db in teams("own_qz_context").await {
        let team = Team::new().set(Team::name, "New");
        let none: [Player; 0] = [];
        let held = |context| Team::players.holding(&none).on(context);
        team.validate_children(held(Context::Create)).unwrap_err();
        team.validate_children(held(Context::Update)).unwrap();
        let stored = Team::find(1).on(&db).await.unwrap();
        stored.valid_with(held(Context::Update)).unwrap_err();
        stored.valid_with(held(Context::Create)).unwrap();
    }
}

/// Rails `collection_singular_ids=`: the message says which of the ids have no row.
#[tokio::test]
async fn setting_ids_names_the_ones_that_are_missing() {
    for db in teams("own_qz_ids").await {
        let db = &db;
        let team = Team::find(1).on(db).await.unwrap();
        let set = async |ids: &[i64]| {
            let ids: Vec<Id<Player>> = ids.iter().copied().map(Id::new).collect();
            let refused = team.assoc(Team::players).set_ids(ids).on(db).await;
            refused.unwrap_err().to_string()
        };
        assert_eq!(
            set(&[1, 90]).await,
            "Couldn't find all Players with 'id': (1, 90) (found 1 results, but was looking for 2). \
             Couldn't find Player with id 90."
        );
        assert_eq!(
            set(&[1, 90, 2, 80, 90]).await,
            "Couldn't find all Players with 'id': (1, 90, 2, 80, 90) (found 2 results, but was looking for 5). \
             Couldn't find Players with ids 90, 80, 90."
        );
        assert_eq!(set(&[90]).await, "Couldn't find Player with 'id'=90");
        assert_eq!(
            team.assoc(Team::players).ids().on(db).await.unwrap().len(),
            2
        );
    }
}
