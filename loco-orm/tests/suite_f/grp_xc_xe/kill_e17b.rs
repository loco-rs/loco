//! Tests that pin `write.rs` behaviour the mutation run (`scripts/orm/mutants.sh`, shard 1/20) found untested:
//! `has_many .. presence` on a plain create and on an update (`check_all`), and uniqueness on a deterministic
//! encrypted attribute (`unique_taken`: one query per stored form, none when the check is case-insensitive).
//! SQLite always; PostgreSQL when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::OnceLock;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Graph;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Previous, Scheme};

// ---- `has_many .. presence` -------------------------------------------------------------------------------

#[model(table_name = "kill_e17b_teams")]
#[has_many(players: Player, foreign_key = team_id, presence)]
pub struct Team {
    pub id: Id<Team>,
    pub name: String,
}

#[model(table_name = "kill_e17b_players")]
pub struct Player {
    pub id: Id<Player>,
    pub team_id: Option<Id<Team>>,
}

async fn presence_checks(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    // A new owner built on its own has no children: `players` is blank.
    let Err(Error::Validation(e)) = Team::new().set(Team::name, "a").create().on(db).await else {
        panic!("a plain create of an owner with `presence` must fail");
    };
    assert_eq!(
        e.details()
            .filter(|(c, k, _)| *c == "players" && k.code() == "blank")
            .count(),
        1
    );
    assert_eq!(Team::query().count().on(db).await?, 0);

    // With a child attached the graph saves it, and a later update of the owner alone is not a create: it passes.
    let team = Graph::create(Team::new().set(Team::name, "b"))
        .has_many(Team::players, Player::new())
        .save()
        .on(db)
        .await?;
    let team = team.change().set(Team::name, "c").update().on(db).await?;
    assert_eq!(team.name, "c");
    Ok(())
}

#[tokio::test]
async fn kill_presence_sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    presence_checks(
        &db,
        &[
            "CREATE TABLE kill_e17b_teams (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE kill_e17b_players (id INTEGER PRIMARY KEY AUTOINCREMENT, team_id INTEGER)",
        ],
    )
    .await
}

#[tokio::test]
async fn kill_presence_postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    presence_checks(
        &db,
        &[
            "DROP TABLE IF EXISTS kill_e17b_players, kill_e17b_teams",
            "CREATE TABLE kill_e17b_teams (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE kill_e17b_players (id bigserial PRIMARY KEY, team_id bigint)",
        ],
    )
    .await
}

// ---- uniqueness on a deterministic encrypted attribute ---------------------------------------------------------

fn keys() -> &'static Encryptor {
    static KEYS: OnceLock<Encryptor> = OnceLock::new();
    KEYS.get_or_init(|| {
        let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "kill-primary", "deterministic_key": "kill-det", "key_derivation_salt": "kill-salt",
            "support_unencrypted_data": true
        }))
        .unwrap();
        Encryptor::new(&cfg).unwrap()
    })
}

fn previous() -> &'static [Previous] {
    static P: OnceLock<[Previous; 1]> = OnceLock::new();
    &P.get_or_init(|| {
        [Previous {
            encryptor: keys,
            deterministic: true,
            downcase: false,
        }]
    })[..]
}

pub struct Det;
impl Scheme for Det {
    const DETERMINISTIC: bool = true;
    fn previous() -> &'static [Previous] {
        previous()
    }
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

#[model(table_name = "kill_e17b_people")]
pub struct Person {
    pub id: Id<Person>,
    #[validate(uniqueness)]
    pub ssn: Encrypted<Det>,
}

#[model(table_name = "kill_e17b_folks")]
pub struct Folk {
    pub id: Id<Folk>,
    #[validate(uniqueness(case_insensitive))]
    pub ssn: Encrypted<Det>,
}

fn taken(r: Result<impl Sized>) -> usize {
    match r {
        Err(Error::Validation(e)) => e
            .details()
            .filter(|(c, k, _)| *c == "ssn" && k.code() == "taken")
            .count(),
        Err(other) => panic!("{other}"),
        Ok(_) => 0,
    }
}

async fn encrypted_checks(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Person::new()
        .set(Person::ssn, Encrypted::new("111"))
        .create()
        .on(db)
        .await?;
    // Current ciphertext and the previous scheme's are the same string: one `taken` per query, so two.
    assert_eq!(
        taken(
            Person::new()
                .set(Person::ssn, Encrypted::new("111"))
                .create()
                .on(db)
                .await
        ),
        2
    );
    // A clear-text row is found by the clear-text query only.
    raw::execute("INSERT INTO kill_e17b_people (ssn) VALUES ('222')")
        .run()
        .on(db)
        .await?;
    assert_eq!(
        taken(
            Person::new()
                .set(Person::ssn, Encrypted::new("222"))
                .create()
                .on(db)
                .await
        ),
        1
    );
    assert_eq!(
        taken(
            Person::new()
                .set(Person::ssn, Encrypted::new("333"))
                .create()
                .on(db)
                .await
        ),
        0
    );
    // A case-insensitive rule runs the one lowered comparison over the stored ciphertext, not one query per form:
    // the clear-text row is not found.
    raw::execute("INSERT INTO kill_e17b_folks (ssn) VALUES ('444')")
        .run()
        .on(db)
        .await?;
    assert_eq!(
        taken(
            Folk::new()
                .set(Folk::ssn, Encrypted::new("444"))
                .create()
                .on(db)
                .await
        ),
        0
    );
    Ok(())
}

#[tokio::test]
async fn kill_encrypted_unique_sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    encrypted_checks(
        &db,
        &[
            "CREATE TABLE kill_e17b_people (id INTEGER PRIMARY KEY AUTOINCREMENT, ssn TEXT NOT NULL)",
            "CREATE TABLE kill_e17b_folks (id INTEGER PRIMARY KEY AUTOINCREMENT, ssn TEXT NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn kill_encrypted_unique_postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    encrypted_checks(
        &db,
        &[
            "DROP TABLE IF EXISTS kill_e17b_people, kill_e17b_folks",
            "CREATE TABLE kill_e17b_people (id bigserial PRIMARY KEY, ssn text NOT NULL)",
            "CREATE TABLE kill_e17b_folks (id bigserial PRIMARY KEY, ssn text NOT NULL)",
        ],
    )
    .await
}
