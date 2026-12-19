//! Rails `multiple_db_test.rb` rows (D662). Rails binds each model class to a connection
//! pool; here every call names its `Db` (see `features_multiple_databases.rs`), so the
//! rows become "courses live in one handle, entrants in another, colleges in a third",
//! associations load across handles by naming the handle that holds the other side, and
//! transactions are per handle.
#![allow(
    non_snake_case,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]

use super::common;

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "md_colleges")]
#[has_many(courses: Course)]
pub struct College {
    pub id: Id<College>,
    pub name: String,
}

#[model(table_name = "md_courses")]
#[belongs_to(college: College)]
#[has_many(entrants: Entrant)]
pub struct Course {
    pub id: Id<Course>,
    pub college_id: Id<College>,
    pub name: String,
}

#[model(table_name = "md_entrants")]
#[belongs_to(course: Course)]
pub struct Entrant {
    pub id: Id<Entrant>,
    pub course_id: Id<Course>,
    pub name: String,
}

struct Dbs {
    courses: Db,
    entrants: Db,
    colleges: Db,
}

async fn make() -> Dbs {
    let mk = async |ddl: &[&str]| {
        let db = Db::connect("sqlite::memory:").await.unwrap();
        for d in ddl {
            raw::execute(d).run().on(&db).await.unwrap();
        }
        db
    };
    let courses = mk(&[
        "CREATE TABLE md_courses (id INTEGER PRIMARY KEY, college_id INTEGER NOT NULL, name TEXT NOT NULL)",
        "INSERT INTO md_courses VALUES (1, 1, 'Ruby Development'), (2, 1, 'Java Development')",
    ])
    .await;
    let entrants = mk(&[
        "CREATE TABLE md_entrants (id INTEGER PRIMARY KEY, course_id INTEGER NOT NULL, name TEXT NOT NULL)",
        "INSERT INTO md_entrants VALUES (1, 1, 'Ruby Developer'), (2, 1, 'Ruby Guru'), (3, 2, 'Java Lover')",
    ])
    .await;
    let colleges = mk(&[
        "CREATE TABLE md_colleges (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
        "INSERT INTO md_colleges VALUES (1, 'Nicholas')",
    ])
    .await;
    Dbs {
        courses,
        entrants,
        colleges,
    }
}

#[tokio::test]
async fn multiple_db__test_find() -> Result<()> {
    let d = make().await;
    let names = |c: &Course| c.name.clone();
    assert_eq!(
        names(&Course::find(1).on(&d.courses).await?),
        "Ruby Development"
    );
    assert_eq!(
        names(&Course::find(2).on(&d.courses).await?),
        "Java Development"
    );
    for (id, name) in [(1, "Ruby Developer"), (2, "Ruby Guru"), (3, "Java Lover")] {
        assert_eq!(Entrant::find(id).on(&d.entrants).await?.name, name);
    }
    // A model asked of the wrong handle finds nothing: the databases are separate.
    assert!(Course::find(1).on(&d.entrants).await.is_err());
    Ok(())
}

#[tokio::test]
async fn multiple_db__test_associations() -> Result<()> {
    let d = make().await;
    let c1 = Course::find(1).on(&d.courses).await?;
    assert_eq!(
        c1.related(Course::entrants).count().on(&d.entrants).await?,
        2
    );
    let e1 = Entrant::find(1).on(&d.entrants).await?;
    assert_eq!(
        e1.related(Entrant::course)
            .first()
            .on(&d.courses)
            .await?
            .unwrap()
            .id,
        c1.id
    );
    let c2 = Course::find(2).on(&d.courses).await?;
    assert_eq!(
        c2.related(Course::entrants).count().on(&d.entrants).await?,
        1
    );
    let e3 = Entrant::find(3).on(&d.entrants).await?;
    assert_eq!(
        e3.related(Entrant::course)
            .first()
            .on(&d.courses)
            .await?
            .unwrap()
            .id,
        c2.id
    );
    Ok(())
}

#[tokio::test]
async fn multiple_db__test_transactions_across_databases() -> Result<()> {
    let d = make().await;
    let mut c1 = Course::find(1).on(&d.courses).await?;
    let mut e1 = Entrant::find(1).on(&d.entrants).await?;
    let outcome: Result<()> = d
        .courses
        .transaction(async |ctx| -> Result<()> {
            d.entrants
                .transaction(async |etx| -> Result<()> {
                    c1 = c1
                        .clone()
                        .change()
                        .set(Course::name, "Typo")
                        .update()
                        .on(ctx)
                        .await?;
                    e1 = e1
                        .clone()
                        .change()
                        .set(Entrant::name, "Typo")
                        .update()
                        .on(etx)
                        .await?;
                    Err(Error::aborted::<Course>(Op::Update))
                })
                .await
        })
        .await;
    assert!(outcome.is_err());
    // the in-memory copies keep the edit; both databases rolled back
    assert_eq!(c1.name, "Typo");
    assert_eq!(e1.name, "Typo");
    assert_eq!(
        Course::find(1).on(&d.courses).await?.name,
        "Ruby Development"
    );
    assert_eq!(
        Entrant::find(1).on(&d.entrants).await?.name,
        "Ruby Developer"
    );
    Ok(())
}

#[tokio::test]
async fn multiple_db__test_count_on_custom_connection() -> Result<()> {
    let d = make().await;
    assert_eq!(College::count().on(&d.colleges).await?, 1);
    // the primary-style handles hold no colleges table
    assert!(College::count().on(&d.courses).await.is_err());
    Ok(())
}

#[tokio::test]
async fn multiple_db__test_associations_should_work_when_model_has_no_connection() -> Result<()> {
    let d = make().await;
    let college = College::query().first().on(&d.colleges).await?.unwrap();
    let course = college
        .related(College::courses)
        .first()
        .on(&d.courses)
        .await?;
    assert_eq!(course.unwrap().name, "Ruby Development");
    Ok(())
}

/// The same split on Postgres: three schemas stand for three databases.
#[tokio::test]
async fn multiple_db__postgres_three_handles() -> Result<()> {
    let Some(courses) = common::pg("md_courses").await else {
        return Ok(());
    };
    let entrants = common::pg("md_entrants").await.unwrap();
    let colleges = common::pg("md_colleges").await.unwrap();
    for (db, ddl) in [
        (&courses, "CREATE TABLE md_courses (id BIGINT PRIMARY KEY, college_id BIGINT NOT NULL, name TEXT NOT NULL); INSERT INTO md_courses VALUES (1, 1, 'Ruby Development'), (2, 1, 'Java Development')"),
        (&entrants, "CREATE TABLE md_entrants (id BIGINT PRIMARY KEY, course_id BIGINT NOT NULL, name TEXT NOT NULL); INSERT INTO md_entrants VALUES (1, 1, 'Ruby Developer'), (2, 1, 'Ruby Guru'), (3, 2, 'Java Lover')"),
        (&colleges, "CREATE TABLE md_colleges (id BIGINT PRIMARY KEY, name TEXT NOT NULL); INSERT INTO md_colleges VALUES (1, 'Nicholas')"),
    ] {
        for stmt in ddl.split("; ") {
            raw::execute(stmt).run().on(db).await?;
        }
    }
    let c1 = Course::find(1).on(&courses).await?;
    assert_eq!(c1.related(Course::entrants).count().on(&entrants).await?, 2);
    let e3 = Entrant::find(3).on(&entrants).await?;
    assert_eq!(
        e3.related(Entrant::course)
            .first()
            .on(&courses)
            .await?
            .unwrap()
            .id
            .to_string(),
        "2"
    );
    assert_eq!(College::count().on(&colleges).await?, 1);
    let college = College::query().first().on(&colleges).await?.unwrap();
    assert!(college
        .related(College::courses)
        .first()
        .on(&courses)
        .await?
        .is_some());
    let undone: Result<()> = courses
        .transaction(async |ctx| -> Result<()> {
            entrants
                .transaction(async |etx| -> Result<()> {
                    c1.clone()
                        .change()
                        .set(Course::name, "Typo")
                        .update()
                        .on(ctx)
                        .await?;
                    e3.clone()
                        .change()
                        .set(Entrant::name, "Typo")
                        .update()
                        .on(etx)
                        .await?;
                    Err(Error::aborted::<Course>(Op::Update))
                })
                .await
        })
        .await;
    assert!(undone.is_err());
    assert_eq!(Course::find(1).on(&courses).await?.name, "Ruby Development");
    assert_eq!(Entrant::find(3).on(&entrants).await?.name, "Java Lover");
    Ok(())
}
