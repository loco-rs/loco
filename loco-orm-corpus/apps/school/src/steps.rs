//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{Error, Window};
use serde_json::{json, Value};

use crate::schema::{Course, Enrollment, Prerequisite, Student};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("L01", |db| Box::pin(l01(db))),
    ("L02", |db| Box::pin(l02(db))),
    ("L03", |db| Box::pin(l03(db))),
    ("L04", |db| Box::pin(l04(db))),
    ("L05", |db| Box::pin(l05(db))),
    ("L06", |db| Box::pin(l06(db))),
    ("L07", |db| Box::pin(l07(db))),
    ("L08", |db| Box::pin(l08(db))),
    ("L09", |db| Box::pin(l09(db))),
    ("L10", |db| Box::pin(l10(db))),
    ("L11", |db| Box::pin(l11(db))),
    ("L12", |db| Box::pin(l12(db))),
    ("L13", |db| Box::pin(l13(db))),
    ("L14", |db| Box::pin(l14(db))),
    ("L15", |db| Box::pin(l15(db))),
];

loco_orm::alias!(pub Req = Course as "req");
loco_orm::alias!(pub Pre2 = Prerequisite as "p2");

// ------------------------------------------------------------------------------------------
// helpers
// ------------------------------------------------------------------------------------------

struct Fail(String);

impl From<Error> for Fail {
    fn from(e: Error) -> Self {
        Fail(e.label().to_string())
    }
}

fn lab<T: Into<Value>>(r: Result<T, Fail>) -> Value {
    match r {
        Ok(v) => v.into(),
        Err(f) => json!(f.0),
    }
}

fn grade(mut d: Decimal) -> String {
    d.rescale(2);
    d.to_string()
}

async fn stu(db: &Db, name: &str) -> i64 {
    *Student::filter(Student::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .id
        .get()
}

async fn crs(db: &Db, code: &str) -> i64 {
    *Course::filter(Course::code.eq(code))
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .id
        .get()
}

async fn codes(db: &Db) -> BTreeMap<i64, String> {
    Course::all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|c| (*c.id.get(), c.code))
        .collect()
}

/// Enrol `sid` in `cid` for `term`: every prerequisite must be completed at its minimum grade;
/// a full course waitlists. The course row is locked so the count and the insert agree.
async fn enroll(db: &Db, sid: i64, cid: i64, term: &str) -> Result<String, Fail> {
    let term = term.to_string();
    db.transaction(async |tx| {
        let course = Course::find(cid, tx).await?;
        let course = Course::filter(Course::id.eq(course.id))
            .lock()
            .one(tx)
            .await?;
        let reqs: Vec<(i64, String, Decimal)> = Prerequisite::query()
            .join_on::<Course, _, _>(Course::id.raw().eq(Prerequisite::required_id))
            .filter(Prerequisite::course_id.eq(cid))
            .order(Course::code)
            .select((
                Prerequisite::required_id,
                Course::code,
                Prerequisite::min_grade,
            ))
            .all(tx)
            .await?;
        let mut missing = Vec::new();
        for (rid, code, min) in reqs {
            let met = Enrollment::filter(
                Enrollment::student_id.eq(sid)
                    & Enrollment::course_id.eq(rid)
                    & Enrollment::status.eq("completed")
                    & Enrollment::grade.ge(min),
            )
            .exists(tx)
            .await?;
            if !met {
                missing.push(code);
            }
        }
        if !missing.is_empty() {
            return Ok(format!("missing:{}", missing.join(",")));
        }
        let taken = Enrollment::filter(
            Enrollment::course_id.eq(cid)
                & Enrollment::term.eq(term.as_str())
                & Enrollment::status.eq("enrolled"),
        )
        .count(tx)
        .await?;
        let status = if taken < i64::from(course.capacity) {
            "enrolled"
        } else {
            "waitlisted"
        };
        Enrollment::new()
            .set(Enrollment::student_id, sid)
            .set(Enrollment::course_id, cid)
            .set(Enrollment::term, term.as_str())
            .set(Enrollment::status, status)
            .insert(tx)
            .await?;
        Ok(status.to_string())
    })
    .await
}

// ------------------------------------------------------------------------------------------
// L01-L03: enrolment rules
// ------------------------------------------------------------------------------------------

async fn l01(db: &Db) -> Value {
    let mut out = Vec::new();
    for (s, c) in [
        ("Fay", "MATH101"),
        ("Fay", "MATH201"),
        ("Ana", "CS301"),
        ("Cy", "CS301"),
        ("Ben", "CS201"),
        ("Dee", "ART100"),
    ] {
        let r = match enroll(db, stu(db, s).await, crs(db, c).await, "2026S").await {
            Ok(v) => v,
            Err(f) => format!("error:{}", f.0),
        };
        out.push(json!([s, c, r]));
    }
    json!(out)
}

async fn racer(db: Db, gate: std::sync::Arc<tokio::sync::Barrier>, sid: i64, cid: i64) -> String {
    gate.wait().await;
    let mut tries = 0;
    loop {
        match enroll(&db, sid, cid, "2026S").await {
            Ok(v) => return v,
            Err(Fail(l))
                if (l == "busy"
                    || l == "deadlock"
                    || l == "serialization_failure"
                    || l == "lock_timeout"
                    || l == "statement_timeout")
                    && tries < 8 =>
            {
                tries += 1
            }
            Err(_) => return "error".to_string(),
        }
    }
}

async fn l02(db: &Db) -> Value {
    let lab = crs(db, "LAB1").await;
    let gate = std::sync::Arc::new(tokio::sync::Barrier::new(12));
    let local = tokio::task::LocalSet::new();
    let mut hs = Vec::new();
    for n in 0..12 {
        hs.push(local.spawn_local(racer(db.clone(), gate.clone(), 100 + n, lab)));
    }
    let outs: Vec<String> = local
        .run_until(async {
            let mut v = Vec::new();
            for h in hs {
                v.push(h.await.unwrap());
            }
            v
        })
        .await;
    let n = |s: &str| outs.iter().filter(|o| o.as_str() == s).count();
    let in_db =
        Enrollment::filter(Enrollment::course_id.eq(lab) & Enrollment::status.eq("enrolled"))
            .count(db)
            .await
            .unwrap();
    let out = json!({"enrolled": n("enrolled"), "waitlisted": n("waitlisted"), "errors": n("error"), "seats_taken": in_db});
    Enrollment::filter(Enrollment::course_id.eq(lab))
        .delete_all(db)
        .await
        .unwrap();
    out
}

async fn drop_and_promote(db: &Db, name: &str, code: &str) -> Result<String, Fail> {
    let (sid, cid) = (stu(db, name).await, crs(db, code).await);
    db.transaction(async |tx| {
        let Some(e) = Enrollment::filter(
            Enrollment::student_id.eq(sid)
                & Enrollment::course_id.eq(cid)
                & Enrollment::term.eq("2026S")
                & Enrollment::status.eq("enrolled"),
        )
        .first(tx)
        .await?
        else {
            return Ok("not_enrolled".to_string());
        };
        e.change()
            .set(Enrollment::status, "dropped")
            .update(tx)
            .await?;
        let next = Enrollment::filter(
            Enrollment::course_id.eq(cid)
                & Enrollment::term.eq("2026S")
                & Enrollment::status.eq("waitlisted"),
        )
        .order(Enrollment::id)
        .first(tx)
        .await?;
        match next {
            Some(w) => {
                let who = w.student_id;
                w.change()
                    .set(Enrollment::status, "enrolled")
                    .update(tx)
                    .await?;
                Ok(format!("promoted:{who}"))
            }
            None => Ok("no_waitlist".to_string()),
        }
    })
    .await
}

async fn l03(db: &Db) -> Value {
    let mut out = Vec::new();
    for (n, c) in [("Dee", "ART100"), ("Fay", "ART100"), ("Dee", "ART100")] {
        let r = match drop_and_promote(db, n, c).await {
            Ok(v) => v,
            Err(f) => format!("error:{}", f.0),
        };
        out.push(json!([n, c, r]));
    }
    let art = crs(db, "ART100").await;
    let names: BTreeMap<i64, String> = Student::all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|s| (*s.id.get(), s.name))
        .collect();
    let mut state: Vec<(String, String)> =
        Enrollment::filter(Enrollment::course_id.eq(art) & Enrollment::term.eq("2026S"))
            .all(db)
            .await
            .unwrap()
            .into_iter()
            .map(|e| (names[&e.student_id].clone(), e.status))
            .collect();
    state.sort();
    json!({"actions": out, "state": state})
}

// ------------------------------------------------------------------------------------------
// L04-L06: prerequisites as a graph
// ------------------------------------------------------------------------------------------

#[model(table_name = "prereq_reach")]
pub struct Reach {
    #[primary_key]
    pub course_id: i64,
}

async fn required_of(db: &Db, code: &str) -> Vec<String> {
    let from = crs(db, code).await;
    let reach = Query::<Reach>::recursive_cte_distinct(
        Prerequisite::filter(Prerequisite::course_id.eq(from)).select(Prerequisite::required_id),
        |r| {
            r.join_on::<Prerequisite, _, _>(Reach::course_id.eq(Prerequisite::course_id))
                .select(Prerequisite::required_id)
        },
    );
    let ids: Vec<i64> = Reach::query()
        .with_cte(&reach)
        .select(Reach::course_id)
        .all(db)
        .await
        .unwrap();
    let names = codes(db).await;
    let mut out: Vec<String> = ids.into_iter().map(|i| names[&i].clone()).collect();
    out.sort();
    out
}

async fn l04(db: &Db) -> Value {
    json!({
        "CS401": required_of(db, "CS401").await,
        "CS201": required_of(db, "CS201").await,
        "MATH101": required_of(db, "MATH101").await,
        "G0005": required_of(db, "G0005").await,
    })
}

async fn l05(db: &Db) -> Value {
    let rows: Vec<(String, String, Decimal)> = Prerequisite::query()
        .join_on::<Course, _, _>(Course::id.raw().eq(Prerequisite::course_id))
        .join_as::<Req, _, _>(Req::col(Course::id).raw().eq(Prerequisite::required_id))
        .filter(Prerequisite::course_id.lt(100))
        .order((Course::code, Req::col(Course::code)))
        .select((
            Course::code,
            Req::col(Course::code),
            Prerequisite::min_grade,
        ))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(c, r, g)| json!([c, r, grade(g)]))
        .collect::<Vec<_>>())
}

async fn l06(db: &Db) -> Value {
    let rows: Vec<(i64, i64, i64)> = Prerequisite::query()
        .join_as::<Pre2, _, _>(
            Prerequisite::required_id.eq(Pre2::col(Prerequisite::required_id))
                & Prerequisite::course_id.lt(Pre2::col(Prerequisite::course_id)),
        )
        .order((
            Prerequisite::required_id,
            Prerequisite::course_id,
            Pre2::col(Prerequisite::course_id),
        ))
        .select((
            Prerequisite::required_id,
            Prerequisite::course_id,
            Pre2::col(Prerequisite::course_id),
        ))
        .all(db)
        .await
        .unwrap();
    let names = codes(db).await;
    json!(rows
        .into_iter()
        .map(|(r, a, b)| json!([names[&r], names[&a], names[&b]]))
        .collect::<Vec<_>>())
}

// ------------------------------------------------------------------------------------------
// L07-L08: grades
// ------------------------------------------------------------------------------------------

async fn l07(db: &Db) -> Value {
    let rows: Vec<(String, Option<Decimal>, Option<i64>)> = Enrollment::query()
        .join_on::<Student, _, _>(Student::id.raw().eq(Enrollment::student_id))
        .join_on::<Course, _, _>(Course::id.raw().eq(Enrollment::course_id))
        .filter(Enrollment::status.eq("completed"))
        .group(Student::name)
        .select((
            Student::name,
            sum(Enrollment::grade * loco_orm::expr::cast::<Decimal, _>(Course::credits)),
            sum(Course::credits),
        ))
        .order(Student::name)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(n, p, c)| json!({"name": n, "points": p.map(grade), "credits": c}))
        .collect::<Vec<_>>())
}

async fn l08(db: &Db) -> Value {
    let rows: Vec<(String, i64, Option<Decimal>)> = Enrollment::query()
        .join_on::<Student, _, _>(Student::id.raw().eq(Enrollment::student_id))
        .filter(Enrollment::status.eq("completed"))
        .group(Student::name)
        .having(count().ge(2))
        .select((Student::name, count(), sum(Enrollment::grade)))
        .order((sum(Enrollment::grade).desc(), Student::name))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(n, c, s)| json!([n, c, s.map(grade)]))
        .collect::<Vec<_>>())
}

// ------------------------------------------------------------------------------------------
// L09-L12: constraints, joins, bulk writes, deletes
// ------------------------------------------------------------------------------------------

macro_rules! tryit {
    ($db:expr, |$tx:ident| $body:expr) => {
        match $db
            .transaction(async |$tx| -> Result<(), Fail> {
                $body;
                Ok(())
            })
            .await
        {
            Ok(()) => json!(null),
            Err(Fail(l)) => json!(l),
        }
    };
}

async fn l09(db: &Db) -> Value {
    let ana = stu(db, "Ana").await;
    let math = crs(db, "MATH101").await;
    json!({
        "dup_email": tryit!(db, |tx| Student::new().set(Student::email, "ana@school.test").set(Student::name, "X").set(Student::standing, "good").insert(tx).await?),
        "bad_standing": tryit!(db, |tx| Student::new().set(Student::email, "x@school.test").set(Student::name, "X").set(Student::standing, "expelled").insert(tx).await?),
        "zero_credits": tryit!(db, |tx| Course::new().set(Course::code, "NEW1").set(Course::title, "New").set(Course::credits, 0).set(Course::capacity, 5).insert(tx).await?),
        "self_prereq": tryit!(db, |tx| Prerequisite::new().set(Prerequisite::course_id, math).set(Prerequisite::required_id, math).set(Prerequisite::min_grade, Decimal::new(200, 2)).insert(tx).await?),
        "dup_prereq": tryit!(db, |tx| Prerequisite::new().set(Prerequisite::course_id, 2).set(Prerequisite::required_id, 1).set(Prerequisite::min_grade, Decimal::new(100, 2)).insert(tx).await?),
        "no_course": tryit!(db, |tx| Enrollment::new().set(Enrollment::student_id, ana).set(Enrollment::course_id, 9999).set(Enrollment::term, "2026S").set(Enrollment::status, "enrolled").insert(tx).await?),
        "grade_range": tryit!(db, |tx| Enrollment::new().set(Enrollment::student_id, ana).set(Enrollment::course_id, math).set(Enrollment::term, "2030X").set(Enrollment::status, "completed").set(Enrollment::grade, Some(Decimal::new(450, 2))).insert(tx).await?),
        "bad_status": tryit!(db, |tx| Enrollment::new().set(Enrollment::student_id, ana).set(Enrollment::course_id, math).set(Enrollment::term, "2030X").set(Enrollment::status, "ghost").insert(tx).await?),
    })
}

async fn l10(db: &Db) -> Value {
    // anti-join: students (anchors) with no enrolment at all
    let none: Vec<String> = Student::query()
        .left_join_on::<Enrollment, _, _>(Student::id.raw().eq(Enrollment::student_id))
        .filter(Enrollment::id.is_null() & Student::id.raw().lt(100))
        .order(Student::name)
        .select(Student::name)
        .all(db)
        .await
        .unwrap();
    // every anchor course with its enrolment count, zero included
    let per: Vec<(String, i64)> = Course::query()
        .left_join_on::<Enrollment, _, _>(Course::id.raw().eq(Enrollment::course_id))
        .filter(Course::id.raw().lt(100))
        .group(Course::code)
        .select((Course::code, count_of(Enrollment::id)))
        .order(Course::code)
        .all(db)
        .await
        .unwrap();
    json!({"no_enrollments": none, "per_course": per})
}

async fn l11(db: &Db) -> Value {
    let fay = stu(db, "Fay").await;
    let (cs, math, art) = (
        crs(db, "CS101").await,
        crs(db, "MATH101").await,
        crs(db, "ART100").await,
    );
    let out: Result<u64, Fail> = db
        .transaction(async |tx| {
            let rows =
                [(cs, "enrolled"), (math, "enrolled"), (art, "waitlisted")].map(|(c, st)| {
                    Enrollment::new()
                        .set(Enrollment::student_id, fay)
                        .set(Enrollment::course_id, c)
                        .set(Enrollment::term, "2026S")
                        .set(Enrollment::status, st)
                });
            Ok(Enrollment::insert_all(rows)
                .on_conflict_ignore()
                .run(tx)
                .await?)
        })
        .await;
    let names = codes(db).await;
    let mut fays: Vec<(String, String)> = Enrollment::filter(Enrollment::student_id.eq(fay))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|e| (names[&e.course_id].clone(), e.status))
        .collect();
    fays.sort();
    json!({"inserted": lab(out), "fay": fays})
}

async fn l12(db: &Db) -> Value {
    let (math, cs4) = (crs(db, "MATH101").await, crs(db, "CS401").await);
    let ben = stu(db, "Ben").await;
    let before = (
        Prerequisite::filter(Prerequisite::course_id.eq(cs4))
            .count(db)
            .await
            .unwrap(),
        Enrollment::filter(Enrollment::student_id.eq(ben))
            .count(db)
            .await
            .unwrap(),
    );
    let blocked: Result<u64, Fail> = db
        .transaction(async |tx| {
            Ok(Course::filter(Course::id.raw().eq(math))
                .delete_all(tx)
                .await?)
        })
        .await;
    let blocked_ref: Result<u64, Fail> = db
        .transaction(async |tx| {
            Ok(
                Course::filter(Course::id.raw().eq(*crs_id(tx, "CS301").await?.id.get()))
                    .delete_all(tx)
                    .await?,
            )
        })
        .await;
    let gone: Result<u64, Fail> = db
        .transaction(async |tx| {
            Ok(Course::filter(Course::id.raw().eq(cs4))
                .delete_all(tx)
                .await?)
        })
        .await;
    let ben_gone: Result<u64, Fail> = db
        .transaction(async |tx| {
            Ok(Student::filter(Student::id.raw().eq(ben))
                .delete_all(tx)
                .await?)
        })
        .await;
    json!({
        "enrolled_course": lab(blocked),
        "required_course": lab(blocked_ref),
        "free_course": lab(gone),
        "student": lab(ben_gone),
        "before": [before.0, before.1],
        "prereqs_left": Prerequisite::filter(Prerequisite::course_id.eq(cs4)).count(db).await.unwrap(),
        "ben_enrollments": Enrollment::filter(Enrollment::student_id.eq(ben)).count(db).await.unwrap(),
    })
}

async fn crs_id(tx: &impl Executor, code: &str) -> Result<Course, Error> {
    Course::filter(Course::code.eq(code)).sole(tx).await
}

async fn l13(db: &Db) -> Value {
    let rows: Vec<(i64, i64, Option<Decimal>, i64)> = Enrollment::query()
        .filter(Enrollment::status.eq("completed"))
        .select((
            Enrollment::course_id,
            Enrollment::student_id,
            Enrollment::grade,
            row_number().over(
                Window::new()
                    .partition_by(Enrollment::course_id)
                    .order((Enrollment::grade.desc(), Enrollment::student_id)),
            ),
        ))
        .order((
            Enrollment::course_id,
            Enrollment::grade.desc(),
            Enrollment::student_id,
        ))
        .all(db)
        .await
        .unwrap();
    let names = codes(db).await;
    json!(rows
        .into_iter()
        .filter(|r| r.3 <= 2)
        .map(|(c, s, g, n)| json!([names[&c], s, g.map(grade), n]))
        .collect::<Vec<_>>())
}

async fn l14(db: &Db) -> Value {
    let page: Vec<String> = Student::query()
        .order(Student::email)
        .limit(4)
        .offset(4)
        .select(Student::email)
        .all(db)
        .await
        .unwrap();
    json!({"page": page, "total": Student::count(db).await.unwrap()})
}

async fn l15(db: &Db) -> Value {
    let math3 = crs(db, "MATH301").await;
    let finished =
        Enrollment::filter(Enrollment::course_id.eq(math3) & Enrollment::status.eq("enrolled"))
            .change()
            .set(Enrollment::status, "completed")
            .set(Enrollment::grade, Some(Decimal::new(350, 2)))
            .update_all(db)
            .await
            .unwrap();
    let art = crs(db, "ART100").await;
    let bad: Result<u64, Fail> = db
        .transaction(async |tx| {
            Ok(Enrollment::filter(
                Enrollment::course_id.eq(art) & Enrollment::status.eq("enrolled"),
            )
            .change()
            .set(Enrollment::status, "completed")
            .set(Enrollment::grade, Some(Decimal::new(500, 2)))
            .update_all(tx)
            .await?)
        })
        .await;
    let art_done =
        Enrollment::filter(Enrollment::course_id.eq(art) & Enrollment::status.eq("completed"))
            .count(db)
            .await
            .unwrap();
    json!({"finished": finished, "bad_grade": lab(bad), "art_completed": art_done})
}
