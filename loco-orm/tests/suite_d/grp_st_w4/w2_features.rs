//! Singular association writers (unit W2, D122): `reload` and `build` on the singular proxies
//! and `reattach` / `reattach_ids` over a `has_and_belongs_to_many`. SQL snapshots for SQLite
//! and Postgres; the behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is
//! set. `docs/guide/querying.md` §58 is `guide_example`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "w2f_teams")]
#[has_one(captain: Player, foreign_key = team_id, dependent = nullify)]
#[has_and_belongs_to_many(tags: Tag, join_table = "w2f_tags_teams")]
pub struct Team {
    pub id: Id<Team>,
    pub name: String,
}

#[model(table_name = "w2f_players")]
#[belongs_to(team: Team)]
pub struct Player {
    pub id: Id<Player>,
    pub team_id: Option<Id<Team>>,
    pub name: String,
}

#[model(table_name = "w2f_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE w2f_teams (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE w2f_players (id INTEGER PRIMARY KEY AUTOINCREMENT, team_id INTEGER, name TEXT NOT NULL)",
    "CREATE TABLE w2f_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE w2f_tags_teams (team_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS w2f_tags_teams",
    "DROP TABLE IF EXISTS w2f_tags",
    "DROP TABLE IF EXISTS w2f_players",
    "DROP TABLE IF EXISTS w2f_teams",
    "CREATE TABLE w2f_teams (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE w2f_players (id bigserial PRIMARY KEY, team_id bigint, name text NOT NULL)",
    "CREATE TABLE w2f_tags (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE w2f_tags_teams (team_id bigint NOT NULL, tag_id bigint NOT NULL)",
];

/// Every statement the pool sends once [`Seen::start`] was called, in order.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn on(db: &Db) -> Self {
        let seen = Self::default();
        let sink = seen.0.clone();
        db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
        seen
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// The statements, with the placeholders of the dialect folded to `?`.
fn plain(statements: Vec<String>) -> Vec<String> {
    statements
        .into_iter()
        .map(|s| {
            let mut out = String::new();
            let mut chars = s.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
                    while chars.peek().is_some_and(char::is_ascii_digit) {
                        chars.next();
                    }
                    out.push('?');
                } else {
                    out.push(c);
                }
            }
            out.split(" RETURNING ").next().unwrap().to_owned()
        })
        .filter(|s| {
            !s.starts_with("BEGIN") && !s.starts_with("COMMIT") && !s.starts_with("ROLLBACK")
        })
        .collect()
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);
    let reds = Team::new().set(Team::name, "Reds").create().on(db).await?;
    let blues = Team::new().set(Team::name, "Blues").create().on(db).await?;

    // has_one: create, reload.
    let ann = reds
        .assoc(Team::captain)
        .create(Player::new().set(Player::name, "Ann"))
        .on(db)
        .await?;
    seen.take();
    let again = reds.assoc(Team::captain).reload().on(db).await?.unwrap();
    assert_eq!(again.id, ann.id);
    assert_eq!(
        plain(seen.take()),
        [
            r#"SELECT "w2f_players"."id", "w2f_players"."team_id", "w2f_players"."name" FROM "w2f_players" WHERE "w2f_players"."team_id" = ? ORDER BY "w2f_players"."id" ASC LIMIT ?"#
        ]
    );
    assert!(blues.assoc(Team::captain).reload().on(db).await?.is_none());

    // belongs_to: build writes nothing; reload reads the stored target; set then reload.
    let bob = Player::new()
        .set(Player::name, "Bob")
        .create()
        .on(db)
        .await?;
    assert!(bob.assoc(Player::team).reload().on(db).await?.is_none());
    seen.take();
    let built = bob
        .assoc(Player::team)
        .build(Team::new().set(Team::name, "Greens"));
    assert!(seen.take().is_empty());
    let greens = built.create().on(db).await?;
    assert_eq!(Player::find(bob.id).on(db).await?.team_id, None);
    let bob = bob.assoc(Player::team).set(&greens).on(db).await?;
    seen.take();
    let team = bob.assoc(Player::team).reload().on(db).await?.unwrap();
    assert_eq!(team.id, greens.id);
    assert_eq!(
        plain(seen.take()),
        [
            r#"SELECT "w2f_teams"."id", "w2f_teams"."name" FROM "w2f_teams" WHERE "w2f_teams"."id" = ? ORDER BY "w2f_teams"."id" ASC LIMIT ?"#
        ]
    );

    // habtm: reattach makes exactly the given tags linked; one DELETE for those that left,
    // one INSERT per new tag.
    let a = Tag::new().set(Tag::name, "a").create().on(db).await?;
    let b = Tag::new().set(Tag::name, "b").create().on(db).await?;
    let c = Tag::new().set(Tag::name, "c").create().on(db).await?;
    reds.assoc(Team::tags)
        .replace(&[a.clone(), b.clone()])
        .on(db)
        .await?;
    let names = |t: &Team| {
        let q = t.related(Team::tags).order(Tag::id).all().on(db);
        async move { Ok::<_, Error>(q.await?.into_iter().map(|t| t.name).collect::<Vec<_>>()) }
    };
    assert_eq!(names(&reds).await?, ["a", "b"]);
    seen.take();
    reds.assoc(Team::tags)
        .replace(&[b.clone(), c.clone()])
        .on(db)
        .await?;
    assert_eq!(names(&reds).await?, ["b", "c"]);
    let sql = plain(seen.take());
    assert_eq!(
        sql[1..3],
        [
            r#"DELETE FROM "w2f_tags_teams" WHERE "w2f_tags_teams"."team_id" = ? AND "w2f_tags_teams"."tag_id" IN (?)"#,
            r#"INSERT INTO "w2f_tags_teams" ("team_id", "tag_id") VALUES (?, ?)"#,
        ]
    );
    // The tag rows are untouched; an unchanged list sends no write.
    assert_eq!(Tag::query().count().on(db).await?, 3);
    seen.take();
    reds.assoc(Team::tags)
        .replace(&[c.clone(), b.clone()])
        .on(db)
        .await?;
    assert_eq!(
        plain(seen.take()).len(),
        1,
        "only the read of the linked keys"
    );
    // reattach_ids: by key; an unknown key is NotFound and nothing changes.
    reds.assoc(Team::tags).set_ids([a.id]).on(db).await?;
    assert_eq!(names(&reds).await?, ["a"]);
    let missing = reds
        .assoc(Team::tags)
        .set_ids([b.id, Id::new(9999)])
        .on(db)
        .await;
    assert!(matches!(missing, Err(Error::NotFound { .. })));
    assert_eq!(names(&reds).await?, ["a"]);
    // clearing is the empty list.
    reds.assoc(Team::tags).replace(&[]).on(db).await?;
    assert_eq!(names(&reds).await?, Vec::<String>::new());
    guide_example(db).await
}

/// The guide's example (`docs/guide/querying.md` §58).
async fn guide_example(db: &Db) -> Result<()> {
    let team = Team::new().set(Team::name, "Gold").create().on(db).await?;
    let captain = team
        .assoc(Team::captain)
        .create(Player::new().set(Player::name, "Cy"))
        .on(db)
        .await?;
    let fresh = team.assoc(Team::captain).reload().on(db).await?;
    assert_eq!(fresh.map(|p| p.id), Some(captain.id));
    let tag = Tag::new().set(Tag::name, "x").create().on(db).await?;
    team.assoc(Team::tags).replace(&[tag]).on(db).await?;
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
        eprintln!("w2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for table in ["tags_teams", "tags", "players", "teams"] {
        raw::execute(&format!("DROP TABLE w2f_{table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
