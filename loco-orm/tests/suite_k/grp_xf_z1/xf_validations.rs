//! Validations the way Rails runs them (XF, D1850; corpus app `validations`): `numericality(..)` options with
//! Rails' error types, errors listed in declaration order (a `unique` failure where its rule stands), and a
//! `required` `belongs_to` whose foreign key is implicit. SQLite always; Postgres when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::ValidationErrors;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Graph;

#[model(table_name = "xfv_things")]
pub struct Thing {
    pub id: Id<Thing>,
    #[validate(presence, uniqueness)]
    pub code: String,
    #[validate(numericality(greater_than = 17, less_than = 120, allow_nil))]
    pub age: Option<i32>,
    #[validate(numericality(greater_than_or_equal_to = 1, equal_to = 4))]
    pub exact: i32,
    #[validate(numericality(other_than = 0, odd))]
    pub odd_one: i32,
    #[validate(numericality(even))]
    pub even_one: i32,
    #[validate(numericality(only_integer, allow_nil))]
    pub ratio: Option<f64>,
    #[validate(length(maximum = 3))]
    pub tag: String,
}

#[model(table_name = "xfv_owners")]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

/// The implicit foreign key `owner_id` is the one checked.
#[model(table_name = "xfv_pets")]
#[belongs_to(owner: Owner, required)]
pub struct Pet {
    pub id: Id<Pet>,
    pub owner_id: Option<Id<Owner>>,
    pub name: String,
}

/// `validates :players, presence: true`.
#[model(table_name = "xfv_teams")]
#[has_many(players: Player, presence)]
pub struct Team {
    pub id: Id<Team>,
    pub name: String,
}

#[model(table_name = "xfv_players")]
#[belongs_to(team: Team)]
pub struct Player {
    pub id: Id<Player>,
    pub team_id: Id<Team>,
    pub name: String,
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE xfv_things (id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT NOT NULL, age INTEGER, exact INTEGER NOT NULL, odd_one INTEGER NOT NULL, even_one INTEGER NOT NULL, ratio REAL, tag TEXT NOT NULL)",
    "CREATE TABLE xfv_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE xfv_pets (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER, name TEXT NOT NULL)",
    "CREATE TABLE xfv_teams (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE xfv_players (id INTEGER PRIMARY KEY AUTOINCREMENT, team_id INTEGER NOT NULL, name TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS xfv_things, xfv_owners, xfv_pets, xfv_teams, xfv_players",
    "CREATE TABLE xfv_things (id bigserial PRIMARY KEY, code text NOT NULL, age integer, exact integer NOT NULL, odd_one integer NOT NULL, even_one integer NOT NULL, ratio double precision, tag text NOT NULL)",
    "CREATE TABLE xfv_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE xfv_pets (id bigserial PRIMARY KEY, owner_id bigint, name text NOT NULL)",
    "CREATE TABLE xfv_teams (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE xfv_players (id bigserial PRIMARY KEY, team_id bigint NOT NULL, name text NOT NULL)",
];

fn kinds(e: &ValidationErrors) -> Vec<(String, String)> {
    e.details()
        .map(|(a, k, _)| (a.to_owned(), k.code().to_owned()))
        .collect()
}

#[allow(
    clippy::unused_async,
    reason = "callers await it, like the other async test helpers"
)]
async fn errors_of(r: Result<Thing>) -> Option<ValidationErrors> {
    match r {
        Err(Error::Validation(e)) => Some(e),
        Err(other) => panic!("{other}"),
        Ok(_) => None,
    }
}

macro_rules! thing {
    ($code:expr, $age:expr, $exact:expr, $odd:expr, $even:expr, $ratio:expr, $tag:expr) => {
        Thing::new()
            .set(Thing::code, $code)
            .set(Thing::age, $age)
            .set(Thing::exact, $exact)
            .set(Thing::odd_one, $odd)
            .set(Thing::even_one, $even)
            .set(Thing::ratio, $ratio)
            .set(Thing::tag, $tag)
    };
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    // A valid row, and Rails' error types for each option.
    thing!("a", Some(30), 4, 3, 2, Some(2.0), "ok")
        .create()
        .on(db)
        .await?;
    let bad_ages = [
        (17, "greater_than", "Age must be greater than 17"),
        (120, "less_than", "Age must be less than 120"),
    ];
    for (age, code, message) in bad_ages {
        let e = errors_of(
            thing!("b", Some(age), 4, 3, 2, None, "ok")
                .create()
                .on(db)
                .await,
        )
        .await
        .unwrap();
        assert_eq!(kinds(&e), [("age".to_owned(), code.to_owned())]);
        assert_eq!(e.full_messages(), [message]);
    }
    assert!(
        errors_of(thing!("b", None, 4, 3, 2, None, "ok").create().on(db).await)
            .await
            .is_none()
    );
    let e = errors_of(
        thing!("c", Some(30), 0, 0, 3, Some(1.5), "ok")
            .create()
            .on(db)
            .await,
    )
    .await
    .unwrap();
    assert_eq!(
        kinds(&e),
        [
            ("exact", "greater_than_or_equal_to"),
            ("exact", "equal_to"),
            ("odd_one", "other_than"),
            ("odd_one", "odd"),
            ("even_one", "even"),
            ("ratio", "not_an_integer")
        ]
        .map(|(a, k)| (a.to_owned(), k.to_owned()))
    );
    assert_eq!(
        e.full_messages(),
        [
            "Exact must be greater than or equal to 1",
            "Exact must be equal to 4",
            "Odd one must be other than 0",
            "Odd one must be odd",
            "Even one must be even",
            "Ratio must be an integer"
        ]
    );
    let e = errors_of(
        thing!("c", Some(30), 5, 2, 2, None, "ok")
            .create()
            .on(db)
            .await,
    )
    .await
    .unwrap();
    assert_eq!(
        kinds(&e),
        [
            ("exact".to_owned(), "equal_to".to_owned()),
            ("odd_one".to_owned(), "odd".to_owned())
        ]
    );
    // Declaration order: the `taken` of `code` comes before the later rules, not after every other rule.
    let e = errors_of(
        thing!("a", Some(10), 4, 3, 2, None, "toolong")
            .create()
            .on(db)
            .await,
    )
    .await
    .unwrap();
    assert_eq!(
        kinds(&e),
        [
            ("code", "taken"),
            ("age", "greater_than"),
            ("tag", "too_long")
        ]
        .map(|(a, k)| (a.to_owned(), k.to_owned()))
    );
    // A required belongs_to with the implicit foreign key `owner_id`: a NULL or missing parent is `must exist`
    // and Rails' error type is `blank` (belongs_to.rb: `validates_presence_of .., message: :required`).
    let owner = Owner::new().set(Owner::name, "o").create().on(db).await?;
    for key in [None, Some(Id::<Owner>::new(999))] {
        match Pet::new()
            .set(Pet::owner_id, key)
            .set(Pet::name, "p")
            .create()
            .on(db)
            .await
        {
            Err(Error::Validation(e)) => {
                assert_eq!(kinds(&e), [("owner".to_owned(), "blank".to_owned())]);
                assert_eq!(e.full_messages(), ["Owner must exist"]);
            }
            other => panic!("expected a validation error, got {other:?}"),
        }
    }
    Pet::new()
        .set(Pet::owner_id, Some(owner.id))
        .set(Pet::name, "p")
        .create()
        .on(db)
        .await?;
    // `validates :players, presence: true`: a new team on its own is `blank`; with a player attached it is saved.
    match Team::new().set(Team::name, "empty").create().on(db).await {
        Err(Error::Validation(e)) => {
            assert_eq!(kinds(&e), [("players".to_owned(), "blank".to_owned())]);
            assert_eq!(e.full_messages(), ["Players can't be blank"]);
        }
        other => panic!("expected a validation error, got {other:?}"),
    }
    assert!(Graph::create(Team::new().set(Team::name, "empty"))
        .validate()
        .is_err());
    let team = Graph::create(Team::new().set(Team::name, "full"))
        .has_many(Team::players, Player::new().set(Player::name, "zed"))
        .save()
        .on(db)
        .await?;
    assert_eq!(
        Player::filter(Player::team_id.eq(team.id))
            .count()
            .on(db)
            .await?,
        1
    );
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
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
