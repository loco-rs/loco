//! Rails `multiple_db_test.rb` (bucket multi-database, D1055): a model is bound to no
//! connection in loco-orm, the `Db` handle passed to each call picks the database, so two
//! models can live in two databases and an association can cross them.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::migrate::{Migrations, Migrator, Schema};
use loco_orm::prelude::*;

use super::common;
use common::UpOnly;

#[model(table_name = "courses")]
#[has_many(entrants: Entrant)]
pub struct Course {
    pub id: Id<Course>,
    pub name: String,
}

#[model(table_name = "entrants")]
#[belongs_to(course: Course)]
pub struct Entrant {
    pub id: Id<Entrant>,
    pub course_id: Id<Course>,
    pub name: String,
}

#[model(table_name = "colleges")]
pub struct College {
    pub id: Id<College>,
    pub name: String,
}

fn up_courses(s: &mut Schema) {
    s.create_table("courses", |t| {
        t.id();
        t.string("name");
    });
}
fn up_entrants(s: &mut Schema) {
    s.create_table("entrants", |t| {
        t.id();
        t.integer("course_id");
        t.string("name");
    });
}
fn up_colleges(s: &mut Schema) {
    s.create_table("colleges", |t| {
        t.id();
        t.string("name");
    });
}

async fn setup(up: fn(&mut Schema)) -> Db {
    let db = common::sqlite().await;
    Migrator::new(&db, Migrations::new().add(1, "m", UpOnly(up)))
        .up()
        .await
        .unwrap();
    db
}

/// Courses in one database, entrants in another, as Rails' `courses`/`entrants` fixtures.
async fn fixtures() -> (Db, Db) {
    let (cdb, edb) = (setup(up_courses).await, setup(up_entrants).await);
    let ruby = Course::new()
        .set(Course::name, "Ruby Development")
        .create()
        .on(&cdb)
        .await
        .unwrap();
    let java = Course::new()
        .set(Course::name, "Java Development")
        .create()
        .on(&cdb)
        .await
        .unwrap();
    for (c, n) in [
        (&ruby, "Ruby Developer"),
        (&ruby, "Ruby Guru"),
        (&java, "Java Lover"),
    ] {
        Entrant::new()
            .set(Entrant::course_id, c.id)
            .set(Entrant::name, n)
            .create()
            .on(&edb)
            .await
            .unwrap();
    }
    (cdb, edb)
}

#[tokio::test]
async fn multiple_db__test_find() {
    let (cdb, edb) = fixtures().await;
    assert_eq!(
        Course::find(Id::new(1)).on(&cdb).await.unwrap().name,
        "Ruby Development"
    );
    assert_eq!(
        Course::find(Id::new(2)).on(&cdb).await.unwrap().name,
        "Java Development"
    );
    assert_eq!(
        Entrant::find(Id::new(1)).on(&edb).await.unwrap().name,
        "Ruby Developer"
    );
    assert_eq!(
        Entrant::find(Id::new(2)).on(&edb).await.unwrap().name,
        "Ruby Guru"
    );
    assert_eq!(
        Entrant::find(Id::new(3)).on(&edb).await.unwrap().name,
        "Java Lover"
    );
}

#[tokio::test]
async fn multiple_db__test_associations() {
    let (cdb, edb) = fixtures().await;
    let c1 = Course::find(Id::new(1)).on(&cdb).await.unwrap();
    assert_eq!(
        c1.related(Course::entrants).count().on(&edb).await.unwrap(),
        2
    );
    let e1 = Entrant::find(Id::new(1)).on(&edb).await.unwrap();
    assert_eq!(e1.course_id, c1.id);
    assert_eq!(Course::find(e1.course_id).on(&cdb).await.unwrap().id, c1.id);
    let c2 = Course::find(Id::new(2)).on(&cdb).await.unwrap();
    assert_eq!(
        c2.related(Course::entrants).count().on(&edb).await.unwrap(),
        1
    );
    let e3 = Entrant::find(Id::new(3)).on(&edb).await.unwrap();
    assert_eq!(e3.course_id, c2.id);
}

#[tokio::test]
async fn multiple_db__test_transactions_across_databases() {
    let (cdb, edb) = fixtures().await;
    let c1 = Course::find(Id::new(1)).on(&cdb).await.unwrap();
    let e1 = Entrant::find(Id::new(1)).on(&edb).await.unwrap();
    let outcome = cdb
        .transaction(async |ctx| {
            edb.transaction(async |etx| {
                c1.clone()
                    .change()
                    .set(Course::name, "Typo")
                    .update()
                    .on(ctx)
                    .await?;
                e1.clone()
                    .change()
                    .set(Entrant::name, "Typo")
                    .update()
                    .on(etx)
                    .await?;
                Err::<(), _>(Error::RolledBack)
            })
            .await
        })
        .await;
    assert!(outcome.is_err());
    assert_eq!(
        Course::find(Id::new(1)).on(&cdb).await.unwrap().name,
        "Ruby Development"
    );
    assert_eq!(
        Entrant::find(Id::new(1)).on(&edb).await.unwrap().name,
        "Ruby Developer"
    );
}

#[tokio::test]
async fn multiple_db__test_count_on_custom_connection() {
    let db = setup(up_colleges).await;
    let primary = common::sqlite().await;
    College::new()
        .set(College::name, "Ruby Academy")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(College::query().count().on(&db).await.unwrap(), 1);
    // The primary database knows nothing of the table.
    assert!(College::query().count().on(&primary).await.is_err());
}

#[tokio::test]
async fn multiple_db__test_associations_should_work_when_model_has_no_connection() {
    // Building a query for a model needs no connection at all; only running it does.
    let _lazy = Course::query().filter(Course::name.eq("x"));
    let _assoc = Entrant::query().filter(Entrant::course_id.eq(Id::<Course>::new(1)));
}
