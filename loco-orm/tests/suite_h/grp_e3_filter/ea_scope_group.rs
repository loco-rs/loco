//! Unit EA (D704): a relation scope that groups (`-> { group(..).having(..) }`), read through
//! `related`; a join refuses it. SQL snapshots for both dialects and a run on SQLite and
//! Postgres (`ORM_PG_URL`). `docs/guide/querying.md` §420.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "ea_g_nests")]
#[has_many(birds: Bird, foreign_key = nest_id)]
#[has_many(
    big_birds: Bird,
    foreign_key = nest_id,
    scope = |q| q.group(Bird::id).having(Bird::weight.gt(1)).records()
)]
pub struct Nest {
    pub id: Id<Nest>,
    pub name: String,
}

#[model(table_name = "ea_g_birds")]
pub struct Bird {
    pub id: Id<Bird>,
    pub nest_id: Option<Id<Nest>>,
    pub weight: i64,
}

#[test]
fn a_grouped_relation_scope_reads_through_related() {
    let nest = Nest {
        id: Id::new(7),
        name: "n".into(),
    };
    let cols = r#""ea_g_birds"."id", "ea_g_birds"."nest_id", "ea_g_birds"."weight""#;
    let s = nest
        .related(Nest::big_birds)
        .to_sql(Dialect::Sqlite)
        .unwrap();
    assert_eq!(
        s,
        format!(
            r#"SELECT {cols} FROM "ea_g_birds" WHERE "ea_g_birds"."nest_id" = ? GROUP BY "ea_g_birds"."id" HAVING "ea_g_birds"."weight" > ?"#
        )
    );
    let p = nest
        .related(Nest::big_birds)
        .to_sql(Dialect::Postgres)
        .unwrap();
    assert_eq!(
        p,
        format!(
            r#"SELECT {cols} FROM "ea_g_birds" WHERE "ea_g_birds"."nest_id" = $1 GROUP BY "ea_g_birds"."id" HAVING "ea_g_birds"."weight" > $2"#
        )
    );
}

#[test]
fn a_join_refuses_a_grouped_relation_scope() {
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let err = Nest::query()
            .joins(Nest::big_birds)
            .to_sql(d)
            .expect_err("grouped scope in a join");
        assert!(err.to_string().contains("groups"), "{err}");
    }
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE ea_g_nests (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE ea_g_birds (id INTEGER PRIMARY KEY AUTOINCREMENT, nest_id INTEGER, weight BIGINT NOT NULL)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS ea_g_birds",
    "DROP TABLE IF EXISTS ea_g_nests",
    "CREATE TABLE ea_g_nests (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE ea_g_birds (id bigserial PRIMARY KEY, nest_id bigint, weight bigint NOT NULL)",
];

async fn run(db: &Db, ddl: &[&str]) {
    for sql in ddl {
        raw::execute(sql).run().on(db).await.unwrap();
    }
    let nest = Nest::new()
        .set(Nest::name, "n")
        .create()
        .on(db)
        .await
        .unwrap();
    for w in [1, 2, 3] {
        Bird::new()
            .set(Bird::nest_id, nest.id)
            .set(Bird::weight, w)
            .create()
            .on(db)
            .await
            .unwrap();
    }
    let heavy = nest
        .related(Nest::big_birds)
        .order(Bird::id)
        .all()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        heavy.iter().map(|b| b.weight).collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert_eq!(nest.related(Nest::birds).count().on(db).await.unwrap(), 3);
}

#[tokio::test]
async fn sqlite() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(&db, &SQLITE_DDL).await;
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = crate::common::pg_test_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    run(&db, &POSTGRES_DDL).await;
}
