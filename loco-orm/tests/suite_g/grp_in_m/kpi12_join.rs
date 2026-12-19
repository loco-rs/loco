//! KPI 12 (D1700): the join features (inner, left, along a declared relation, self-join) executed
//! under the contexts of the maturity space on SQLite and PostgreSQL (when `ORM_PG_URL` is set).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;
use super::scratch;

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "kj_teams")]
#[has_many(players: Player)]
pub struct Team {
    pub id: Id<Team>,
    pub name: String,
}

#[model(table_name = "kj_players")]
#[belongs_to(team: Team)]
#[belongs_to(coach: Player, foreign_key = coach_id)]
pub struct Player {
    pub id: Id<Player>,
    pub team_id: Id<Team>,
    pub coach_id: Option<Id<Player>>,
    pub name: String,
}

alias!(pub Coach = Player as "coaches");

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE kj_teams (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE kj_players (id INTEGER PRIMARY KEY AUTOINCREMENT, team_id INTEGER NOT NULL, \
     coach_id INTEGER, name TEXT NOT NULL)",
];
const PG_DDL: [&str; 2] = [
    "CREATE TABLE kj_teams (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE kj_players (id bigserial PRIMARY KEY, team_id bigint NOT NULL, \
     coach_id bigint, name text NOT NULL)",
];

async fn setup(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let red = Team::new()
        .set(Team::name, "red")
        .create()
        .on(db)
        .await
        .unwrap();
    let blue = Team::new()
        .set(Team::name, "blue")
        .create()
        .on(db)
        .await
        .unwrap();
    let _empty = Team::new()
        .set(Team::name, "empty")
        .create()
        .on(db)
        .await
        .unwrap();
    let ann = Player::new()
        .set(Player::team_id, red.id)
        .set(Player::name, "ann")
        .create()
        .on(db)
        .await
        .unwrap();
    let _bob = Player::new()
        .set(Player::team_id, red.id)
        .set(Player::coach_id, ann.id)
        .set(Player::name, "bob")
        .create()
        .on(db)
        .await
        .unwrap();
    let _cy = Player::new()
        .set(Player::team_id, blue.id)
        .set(Player::coach_id, ann.id)
        .set(Player::name, "cy")
        .create()
        .on(db)
        .await
        .unwrap();
}

/// Every join feature once, on one executor over the seeded rows.
async fn battery(ex: &impl Executor) -> Result<()> {
    // join.inner / join.relation: along the declared belongs_to.
    let inner: Vec<(String, String)> = Player::query()
        .joins(Player::team)
        .order(Player::id)
        .select((Player::name, Team::name))
        .all()
        .on(ex)
        .await?;
    assert_eq!(
        inner,
        [("ann", "red"), ("bob", "red"), ("cy", "blue")]
            .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    // Along has_many: a team with no players drops out of an inner join, stays in a left join.
    let teams_inner: Vec<String> = Team::query()
        .joins(Team::players)
        .group(Team::name)
        .order(Team::name.asc())
        .select(Team::name)
        .all()
        .on(ex)
        .await?;
    assert_eq!(teams_inner, ["blue", "red"]);
    let teams_left: Vec<(String, Option<String>)> = Team::query()
        .left_joins(Team::players)
        .order((Team::name.asc(), Player::name.asc()))
        .select((Team::name, Player::name))
        .all()
        .on(ex)
        .await?;
    assert_eq!(
        teams_left,
        [
            ("blue", Some("cy")),
            ("empty", None),
            ("red", Some("ann")),
            ("red", Some("bob"))
        ]
        .map(|(a, b)| (a.to_string(), b.map(str::to_string)))
    );
    // A filter on the joined table.
    assert_eq!(
        Player::query()
            .joins(Player::team)
            .filter(Team::name.eq("red"))
            .count()
            .on(ex)
            .await?,
        2
    );
    // join.self: the aliased coach, inner and left.
    let coached: Vec<(String, String)> = Player::query()
        .join_alias::<Coach, _, _>(Player::coach)
        .order(Player::id)
        .select((Player::name, Coach::col(Player::name)))
        .all()
        .on(ex)
        .await?;
    assert_eq!(
        coached,
        [("bob", "ann"), ("cy", "ann")].map(|(a, b)| (a.to_string(), b.to_string()))
    );
    let all: Vec<(String, Option<String>)> = Player::query()
        .left_join_alias::<Coach, _, _>(Player::coach)
        .order(Player::id)
        .select((Player::name, Coach::col(Player::name)))
        .all()
        .on(ex)
        .await?;
    assert_eq!(
        all,
        [("ann", None), ("bob", Some("ann")), ("cy", Some("ann"))]
            .map(|(a, b)| (a.to_string(), b.map(str::to_string)))
    );
    Ok(())
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12j_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    let db = Db::connect_with(opts(ConnectOptions::new(&url)))
        .await
        .unwrap();
    setup(&db, &SQLITE_DDL).await;
    out.push(("sqlite", db));
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kj_{name}");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        setup(&db, &PG_DDL).await;
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

macro_rules! nest {
    ($ex:expr;) => { battery($ex).await };
    ($ex:expr; $x:ident $($rest:ident)*) => {
        $ex.transaction(async |$x| -> Result<()> { nest!($x; $($rest)*) }).await
    };
}

#[tokio::test]
async fn j_pool() {
    for (_, db) in each_db("pool", |o| o).await {
        battery(&db).await.unwrap();
    }
}
#[tokio::test]
async fn j_tx() {
    for (_, db) in each_db("tx", |o| o).await {
        nest!(&db; t).unwrap();
    }
}
#[tokio::test]
async fn j_savepoint_d1() {
    for (_, db) in each_db("sp1", |o| o).await {
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test]
async fn j_savepoint_d2() {
    for (_, db) in each_db("sp2", |o| o).await {
        nest!(&db; t s1 s2).unwrap();
    }
}
#[tokio::test]
async fn j_savepoint_d5() {
    for (_, db) in each_db("sp5", |o| o).await {
        nest!(&db; t s1 s2 s3 s4 s5).unwrap();
    }
}
#[tokio::test]
async fn j_pool_size_1() {
    for (_, db) in each_db("p1", |o| o.max_connections(1)).await {
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test(flavor = "current_thread")]
async fn j_rt_current_thread() {
    for (_, db) in each_db("rtc", |o| o).await {
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test]
async fn j_replica() {
    for (_, db) in each_db("rep", |o| o).await {
        battery(&db.replica()).await.unwrap();
    }
}
#[tokio::test]
async fn j_sqlite_wal() {
    for (d, db) in each_db("wal", |o| o).await {
        if d != "sqlite" {
            continue;
        }
        let (mode,) = raw::query::<(String,)>("PRAGMA journal_mode = WAL")
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(mode, "wal");
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test]
async fn j_sqlite_memory() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    setup(&db, &SQLITE_DDL).await;
    battery(&db).await.unwrap();
    nest!(&db; t s1).unwrap();
}
#[tokio::test]
async fn j_pg_schema() {
    let Some(db) = common::pg("kj_schema").await else {
        return;
    };
    setup(&db, &PG_DDL).await;
    battery(&db).await.unwrap();
}
