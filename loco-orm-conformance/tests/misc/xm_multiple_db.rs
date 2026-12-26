//! `multiple_db_test.rb` (D3211), over two databases. `Course` and `College` declare theirs
//! (`#[model(database = "arunit2")]`, Rails' `ARUnit2Model`), `Entrant` uses the primary one, and
//! `Model::routed` gives the database of each model from a [`Registry`]. The rows of a table exist
//! only in the database Rails keeps them in, so a statement sent to the other one finds none.
use loco_orm::prelude::*;
use loco_orm::{Base, Registry, Scope, ShardKey};
use loco_orm_conformance::oracle::{check_held, check_holds, rails_skipped};
use loco_orm_conformance::prelude::*;

#[model(table_name = "colleges", database = "arunit2")]
#[has_many(courses: XmCourse, foreign_key = college_id)]
pub struct XmCollege {
    pub id: Id<XmCollege>,
    pub name: String,
}

#[model(table_name = "courses", database = "arunit2")]
#[belongs_to(college: XmCollege, foreign_key = college_id)]
#[has_many(entrants: XmEntrant, foreign_key = course_id)]
pub struct XmCourse {
    pub id: Id<XmCourse>,
    pub name: String,
    pub college_id: Option<Id<XmCollege>>,
}

#[model(table_name = "entrants")]
#[belongs_to(course: XmCourse, foreign_key = course_id)]
pub struct XmEntrant {
    pub id: Id<XmEntrant>,
    pub name: String,
    pub course_id: Id<XmCourse>,
}

const PRIMARY: Base = Base("ActiveRecord::Base");
const ARUNIT2: Base = Base("arunit2");

fn registry(cx: &Cx) -> Registry {
    Registry::new()
        .connect(PRIMARY, ShardKey::DEFAULT, cx.db().clone())
        .connect(ARUNIT2, ShardKey::DEFAULT, cx.db2().clone())
}

/// The database `M` declares.
fn database<M: Model>(cx: &Cx) -> Db {
    M::routed(&registry(cx), &Scope::new())
        .unwrap()
        .db()
        .clone()
}

/// `create_fixtures("courses")`, `("colleges")`, `("entrants")` (`courses.yml`, `colleges.yml`,
/// `entrants.yml`), each in its own database: the oracle does not dump the second one's rows.
async fn fixtures(cx: &Cx) {
    for sql in [
        "INSERT INTO colleges (id, name) VALUES (1, 'Florida International University')",
        "INSERT INTO courses (id, name, college_id) VALUES (1, 'Ruby Development', 1)",
        "INSERT INTO courses (id, name, college_id) VALUES (2, 'Java Development', NULL)",
    ] {
        loco_orm::raw::execute(sql)
            .run()
            .on(cx.db2())
            .await
            .unwrap();
    }
    for sql in [
        "INSERT INTO entrants (id, name, course_id) VALUES (1, 'Ruby Developer', 1)",
        "INSERT INTO entrants (id, name, course_id) VALUES (2, 'Ruby Guru', 1)",
        "INSERT INTO entrants (id, name, course_id) VALUES (3, 'Java Lover', 2)",
    ] {
        loco_orm::raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
}

#[tokio::test]
async fn multiple_db__test_find() {
    let cx = Cx::isolated_with_second(&[]).await;
    fixtures(&cx).await;
    let courses = &database::<XmCourse>(&cx);
    let entrants = &database::<XmEntrant>(&cx);
    check("L38", &XmCourse::find(1).on(courses).await.unwrap().name);
    check("L40", &XmCourse::find(2).on(courses).await.unwrap().name);
    check("L42", &XmEntrant::find(1).on(entrants).await.unwrap().name);
    check("L44", &XmEntrant::find(2).on(entrants).await.unwrap().name);
    check("L46", &XmEntrant::find(3).on(entrants).await.unwrap().name);
}

#[tokio::test]
async fn multiple_db__test_associations() {
    let cx = Cx::isolated_with_second(&[]).await;
    fixtures(&cx).await;
    let courses = &database::<XmCourse>(&cx);
    let entrants = &database::<XmEntrant>(&cx);
    let c1 = XmCourse::find(1).on(courses).await.unwrap();
    check(
        "L51",
        &c1.related(XmCourse::entrants)
            .count()
            .on(entrants)
            .await
            .unwrap(),
    );
    let e1 = XmEntrant::find(1).on(entrants).await.unwrap();
    let e1_course = e1
        .related(XmEntrant::course)
        .first()
        .on(courses)
        .await
        .unwrap()
        .unwrap();
    check("L53", &e1_course.id);
    let c2 = XmCourse::find(2).on(courses).await.unwrap();
    check(
        "L55",
        &c2.related(XmCourse::entrants)
            .count()
            .on(entrants)
            .await
            .unwrap(),
    );
    let e3 = XmEntrant::find(3).on(entrants).await.unwrap();
    let e3_course = e3
        .related(XmEntrant::course)
        .first()
        .on(courses)
        .await
        .unwrap()
        .unwrap();
    check("L57", &e3_course.id);
}

#[tokio::test]
async fn multiple_db__test_transactions_across_databases() {
    let cx = Cx::isolated_with_second(&[]).await;
    fixtures(&cx).await;
    let courses = &database::<XmCourse>(&cx);
    let entrants = &database::<XmEntrant>(&cx);
    let c1 = XmCourse::find(1).on(courses).await.unwrap();
    let e1 = XmEntrant::find(1).on(entrants).await.unwrap();
    let registry = registry(&cx);
    let course_db = XmCourse::routed(&registry, &Scope::new()).unwrap();
    let entrant_db = XmEntrant::routed(&registry, &Scope::new()).unwrap();
    let mut seen = (String::new(), String::new());
    // `Course.transaction { Entrant.transaction { .. } }`: one transaction in each database.
    let _ = course_db
        .transaction::<_, (), loco_orm::Error>(async |course_tx| {
            entrant_db
                .transaction::<_, (), loco_orm::Error>(async |entrant_tx| {
                    let c1 = c1
                        .change()
                        .set(XmCourse::name, "Typo")
                        .update()
                        .on(course_tx)
                        .await?;
                    let e1 = e1
                        .change()
                        .set(XmEntrant::name, "Typo")
                        .update()
                        .on(entrant_tx)
                        .await?;
                    seen = (c1.name, e1.name);
                    Err(loco_orm::Error::Configuration("No I messed up.".to_owned()))
                })
                .await
        })
        .await;
    check("L87", &seen.0);
    check("L88", &seen.1);
    check("L90", &XmCourse::find(1).on(courses).await.unwrap().name);
    check("L91", &XmEntrant::find(1).on(entrants).await.unwrap().name);
}

#[tokio::test]
async fn multiple_db__test_count_on_custom_connection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated_with_second(&[]).await;
    fixtures(&cx).await;
    let registry = registry(&cx);
    // The connection objects Rails compares are pools here.
    let college = XmCollege::routed(&registry, &Scope::new())
        .unwrap()
        .pool_id();
    let pool = |base| registry.route(base, &Scope::new()).unwrap().pool_id();
    check_held("L101", &["assert_equal"], pool(ARUNIT2) == college);
    check_held("L102", &["refute_equal"], pool(PRIMARY) != college);
    check(
        "L103",
        &XmCollege::query()
            .count()
            .on(&database::<XmCollege>(&cx))
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn multiple_db__test_associations_should_work_when_model_has_no_connection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated_with_second(&[]).await;
    fixtures(&cx).await;
    let college = XmCollege::query()
        .first()
        .on(&database::<XmCollege>(&cx))
        .await
        .unwrap()
        .unwrap();
    let course = college
        .related(XmCollege::courses)
        .first()
        .on(&database::<XmCourse>(&cx))
        .await;
    // `assert_nothing_raised { College.first.courses.first }`.
    check_holds("L107", course.is_ok());
}
