//! Behaviour tests for the Rails `schema_test` rows that need schema-qualified models
//! (`deferred(pg-schema-qualified)`, no trace): habtm over a qualified join table, a
//! non-ASCII table name, and a statement that survives a schema change. PostgreSQL only.

use super::common;
use loco_orm::prelude::*;

#[model(table_name = "st_sq.devs")]
#[has_and_belongs_to_many(projects: Project, join_table = "st_sq.devs_projects")]
pub struct Dev {
    pub id: Id<Dev>,
    pub name: String,
}

#[model(table_name = "st_sq.projects")]
pub struct Project {
    pub id: Id<Project>,
    pub name: String,
}

#[model(table_name = "st_sq.\"Ünï.table\"")]
pub struct Odd {
    pub id: Id<Odd>,
    pub name: String,
}

#[tokio::test]
async fn qualified_habtm_non_ascii_and_schema_change() {
    let Some(db) = common::pg("st_pg_schema_rows").await else {
        return;
    };
    for sql in [
        "DROP SCHEMA IF EXISTS st_sq CASCADE",
        "CREATE SCHEMA st_sq",
        "CREATE TABLE st_sq.devs (id bigserial primary key, name text)",
        "CREATE TABLE st_sq.projects (id bigserial primary key, name text)",
        "CREATE TABLE st_sq.devs_projects (dev_id bigint, project_id bigint)",
        "CREATE TABLE st_sq.\"Ünï.table\" (id bigserial primary key, name text)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let dev = Dev::new()
        .set(Dev::name, "d")
        .create()
        .on(&db)
        .await
        .unwrap();
    let p = dev
        .assoc(Dev::projects)
        .create(Project::new().set(Project::name, "p"))
        .on(&db)
        .await
        .unwrap();
    let (n,): (i64,) = raw::query(&format!(
        "SELECT count(*) FROM st_sq.devs_projects WHERE dev_id = {} AND project_id = {}",
        dev.id.get(),
        p.id.get()
    ))
    .one()
    .on(&db)
    .await
    .unwrap();
    assert_eq!(n, 1);
    assert_eq!(p.name, "p");

    Odd::new()
        .set(Odd::name, "odd")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(Odd::query().count().on(&db).await.unwrap(), 1);

    // A cached statement keeps working after the table changes shape.
    let before = Project::query().all().on(&db).await.unwrap().len();
    raw::execute("ALTER TABLE st_sq.projects ADD COLUMN note text")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(Project::query().all().on(&db).await.unwrap().len(), before);
    raw::execute("DROP SCHEMA st_sq CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
}
