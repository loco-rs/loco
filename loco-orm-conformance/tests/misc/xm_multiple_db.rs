//! `multiple_db_test.rb` (D3211). A loco-orm model is bound to no connection: the `Db` handed to
//! each call picks the database, so Rails' `ARUnit2Model` (courses, colleges) and
//! `ActiveRecord::Base` (entrants) are two handles. The oracle gives a test one database, so the
//! port uses it for both; two separate databases are covered by `tests/qr_multi_db.rs` in loco-orm.
use loco_orm::prelude::*;
use loco_orm_conformance::oracle::{check_held, check_holds, rails_skipped};
use loco_orm_conformance::prelude::*;

#[model(table_name = "colleges")]
#[has_many(courses: XmCourse, foreign_key = college_id)]
pub struct XmCollege {
    pub id: Id<XmCollege>,
    pub name: String,
}

#[model(table_name = "courses")]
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

/// `create_fixtures("courses")`, `("colleges")`, `("entrants")` (`courses.yml`, `colleges.yml`,
/// `entrants.yml`): the fixture sets of Rails' second test database, which the oracle does not dump.
async fn fixtures(cx: &Cx) {
    for sql in [
        "INSERT INTO colleges (id, name) VALUES (1, 'Florida International University')",
        "INSERT INTO courses (id, name, college_id) VALUES (1, 'Ruby Development', 1)",
        "INSERT INTO courses (id, name, college_id) VALUES (2, 'Java Development', NULL)",
        "INSERT INTO entrants (id, name, course_id) VALUES (1, 'Ruby Developer', 1)",
        "INSERT INTO entrants (id, name, course_id) VALUES (2, 'Ruby Guru', 1)",
        "INSERT INTO entrants (id, name, course_id) VALUES (3, 'Java Lover', 2)",
    ] {
        loco_orm::raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
}

#[tokio::test]
async fn multiple_db__test_find() {
    let cx = Cx::isolated(&[]).await;
    fixtures(&cx).await;
    let db = cx.db();
    check("L38", &XmCourse::find(1).on(db).await.unwrap().name);
    check("L40", &XmCourse::find(2).on(db).await.unwrap().name);
    check("L42", &XmEntrant::find(1).on(db).await.unwrap().name);
    check("L44", &XmEntrant::find(2).on(db).await.unwrap().name);
    check("L46", &XmEntrant::find(3).on(db).await.unwrap().name);
}

#[tokio::test]
async fn multiple_db__test_associations() {
    let cx = Cx::isolated(&[]).await;
    fixtures(&cx).await;
    let db = cx.db();
    let c1 = XmCourse::find(1).on(db).await.unwrap();
    check(
        "L51",
        &c1.related(XmCourse::entrants).count().on(db).await.unwrap(),
    );
    let e1 = XmEntrant::find(1).on(db).await.unwrap();
    let e1_course = e1
        .related(XmEntrant::course)
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap();
    check("L53", &e1_course.id);
    let c2 = XmCourse::find(2).on(db).await.unwrap();
    check(
        "L55",
        &c2.related(XmCourse::entrants).count().on(db).await.unwrap(),
    );
    let e3 = XmEntrant::find(3).on(db).await.unwrap();
    let e3_course = e3
        .related(XmEntrant::course)
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap();
    check("L57", &e3_course.id);
}

#[tokio::test]
async fn multiple_db__test_transactions_across_databases() {
    let cx = Cx::isolated(&[]).await;
    fixtures(&cx).await;
    let db = cx.db();
    let c1 = XmCourse::find(1).on(db).await.unwrap();
    let e1 = XmEntrant::find(1).on(db).await.unwrap();
    let mut seen = (String::new(), String::new());
    let _ = db
        .transaction::<_, (), loco_orm::Error>(async |ctx| {
            let c1 = c1
                .change()
                .set(XmCourse::name, "Typo")
                .update()
                .on(ctx)
                .await?;
            let e1 = e1
                .change()
                .set(XmEntrant::name, "Typo")
                .update()
                .on(ctx)
                .await?;
            seen = (c1.name, e1.name);
            Err(loco_orm::Error::Configuration("No I messed up.".to_owned()))
        })
        .await;
    check("L87", &seen.0);
    check("L88", &seen.1);
    check("L90", &XmCourse::find(1).on(db).await.unwrap().name);
    check("L91", &XmEntrant::find(1).on(db).await.unwrap().name);
}

#[tokio::test]
async fn multiple_db__test_count_on_custom_connection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    fixtures(&cx).await;
    // `assert_equal ARUnit2Model.lease_connection, College.lease_connection` and the inequality
    // with `ActiveRecord::Base`'s: connection objects, opaque in the trace.
    for (key, kind) in [("L101", "assert_equal"), ("L102", "refute_equal")] {
        loco_orm_conformance::oracle::unchecked(
            key,
            &[kind],
            "a model has no connection of its own; the query names its database",
        );
    }
    check(
        "L103",
        &XmCollege::query().count().on(cx.db()).await.unwrap(),
    );
}

#[tokio::test]
async fn multiple_db__test_associations_should_work_when_model_has_no_connection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    fixtures(&cx).await;
    let db = cx.db();
    let college = XmCollege::query().first().on(db).await.unwrap().unwrap();
    let course = college.related(XmCollege::courses).first().on(db).await;
    // `assert_nothing_raised { College.first.courses.first }`.
    check_holds("L107", course.is_ok());
}
