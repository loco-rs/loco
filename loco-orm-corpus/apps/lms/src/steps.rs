//! LMS workload steps (L01-L14). Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Attempt, Certificate, Course, Enrollment, Lineage, Module, Progress};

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
];

pub fn now() -> Timestamp {
    "2026-03-01T12:00:00Z".parse().unwrap()
}

fn cid(n: i64) -> Id<Course> {
    Id::new(n)
}
fn eid(n: i64) -> Id<Enrollment> {
    Id::new(n)
}
fn mid(n: i64) -> Id<Module> {
    Id::new(n)
}

async fn slugs(db: &Db, ids: Vec<Id<Course>>) -> Vec<String> {
    Course::filter(Course::id.in_list(ids))
        .order(Course::id)
        .select(Course::slug)
        .all(db)
        .await
        .unwrap()
}

/// L01 catalogue: every course with its prerequisite slug, module count and total points.
async fn l01(db: &Db) -> Value {
    let courses = Course::query().order(Course::id).all(db).await.unwrap();
    let agg: Vec<(Id<Course>, i64, Option<i64>)> = Module::query()
        .group(Module::course_id)
        .select((Module::course_id, count(), sum(Module::max_points)))
        .order(Module::course_id)
        .all(db)
        .await
        .unwrap();
    let out: Vec<Value> = courses
        .iter()
        .map(|c| {
            let (n, pts) = agg
                .iter()
                .find(|a| a.0 == c.id)
                .map_or((0, 0), |a| (a.1, a.2.unwrap_or(0)));
            let pre = c
                .prerequisite_id
                .and_then(|p| courses.iter().find(|x| x.id == p))
                .map(|p| p.slug.clone());
            json!({"slug": c.slug, "level": c.level, "prerequisite": pre, "modules": n, "points": pts})
        })
        .collect();
    json!(out)
}

/// L02 enroll: a new enrollment, the same pair again, an unknown user.
async fn l02(db: &Db) -> Value {
    let make = |user: i64| {
        Enrollment::new()
            .set(Enrollment::user_id, Id::new(user))
            .set(Enrollment::course_id, cid(1))
            .set(Enrollment::status, "active")
            .set(Enrollment::enrolled_at, now())
            .create(db)
    };
    let first = make(6).await;
    let dup = make(6).await;
    let ghost = make(99).await;
    json!([
        first
            .map(|e| json!({"id": e.id.into_inner(), "status": e.status}))
            .unwrap_or_else(|e| json!({"error": e.label()})),
        dup.map(|_| json!("created"))
            .unwrap_or_else(|e| json!({"error": e.label()})),
        ghost
            .map(|_| json!("created"))
            .unwrap_or_else(|e| json!({"error": e.label()})),
    ])
}

async fn progress_of(db: &Db, enrollment: i64) -> Value {
    let rows: Vec<(Id<Module>, i32, i32)> =
        Progress::filter(Progress::enrollment_id.eq(eid(enrollment)))
            .order(Progress::module_id)
            .select((Progress::module_id, Progress::points, Progress::attempts))
            .all(db)
            .await
            .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.0.into_inner(), r.1, r.2]))
        .collect::<Vec<_>>())
}

macro_rules! row {
    ($e:expr, $m:expr, $p:expr, $a:expr) => {
        Progress::new()
            .set(Progress::enrollment_id, eid($e))
            .set(Progress::module_id, mid($m))
            .set(Progress::points, $p)
            .set(Progress::attempts, $a)
            .set(Progress::touched_at, now())
    };
}

/// L03 progress_upsert: insert a new pair, then overwrite it, then overwrite a seeded pair.
async fn l03(db: &Db) -> Value {
    for (e, m, p, a) in [(2, 3, 40, 1), (2, 3, 70, 2), (2, 1, 45, 3)] {
        Progress::upsert(row!(e, m, p, a))
            .on_conflict((Progress::enrollment_id, Progress::module_id))
            .update_all_columns()
            .run(db)
            .await
            .unwrap();
    }
    progress_of(db, 2).await
}

/// L04 progress_counter: a conflict adds to the stored attempts instead of replacing them.
async fn l04(db: &Db) -> Value {
    for (e, m, p, a) in [(5, 1, 35, 1), (5, 1, 35, 4), (5, 3, 10, 1)] {
        Progress::upsert(row!(e, m, p, a))
            .on_conflict((Progress::enrollment_id, Progress::module_id))
            .set(
                Progress::attempts,
                Progress::attempts + excluded(Progress::attempts),
            )
            .run(db)
            .await
            .unwrap();
    }
    progress_of(db, 5).await
}

/// L05 progress_ignore: a conflict keeps the stored row, a new pair is inserted.
async fn l05(db: &Db) -> Value {
    for (e, m, p, a) in [(1, 1, 5, 9), (4, 3, 60, 1)] {
        Progress::upsert(row!(e, m, p, a))
            .on_conflict((Progress::enrollment_id, Progress::module_id))
            .ignore()
            .run(db)
            .await
            .unwrap();
    }
    json!([progress_of(db, 1).await, progress_of(db, 4).await])
}

fn grade(answers: &Value) -> i32 {
    let key = [("q1", "b"), ("q2", "c"), ("q3", "a")];
    key.iter().filter(|(q, a)| answers[*q] == json!(a)).count() as i32
}

/// L06 quiz_attempts: JSON answers written, read back, graded and aggregated.
async fn l06(db: &Db) -> Value {
    for (e, m, doc) in [
        (5, 1, json!({"q1": "b", "q2": "z", "q3": "a"})),
        (
            5,
            1,
            json!({"q1": "b", "q2": "c", "q3": "a", "meta": {"secs": 61, "flags": [true, null]}}),
        ),
        (5, 2, json!({"q1": "x"})),
    ] {
        let score = grade(&doc);
        Attempt::new()
            .set(Attempt::enrollment_id, eid(e))
            .set(Attempt::module_id, mid(m))
            .set(Attempt::answers, Json(doc))
            .set(Attempt::score, score)
            .set(Attempt::submitted_at, now())
            .create(db)
            .await
            .unwrap();
    }
    let all = Attempt::query().order(Attempt::id).all(db).await.unwrap();
    type Row = (Id<Enrollment>, Id<Module>, i64, Option<i32>);
    let best: Vec<Row> = Attempt::query()
        .group((Attempt::enrollment_id, Attempt::module_id))
        .select((
            Attempt::enrollment_id,
            Attempt::module_id,
            count(),
            max(Attempt::score),
        ))
        .order((Attempt::enrollment_id, Attempt::module_id))
        .all(db)
        .await
        .unwrap();
    json!({
        "attempts": all.iter().map(|a| json!([a.id.into_inner(), a.enrollment_id.into_inner(), a.module_id.into_inner(), a.answers.0, a.score])).collect::<Vec<_>>(),
        "best": best.iter().map(|b| json!([b.0.into_inner(), b.1.into_inner(), b.2, b.3])).collect::<Vec<_>>(),
    })
}

/// L07 leaderboard: course 1 totals with rank and dense_rank over the totals.
async fn l07(db: &Db) -> Value {
    let in_course = Progress::enrollment_id
        .in_query(Enrollment::filter(Enrollment::course_id.eq(cid(1))).select(Enrollment::id));
    let by_total = || Window::new().order(sum(Progress::points).desc());
    type Row = (Id<Enrollment>, Option<i64>, i64, i64);
    let rows: Vec<Row> = Progress::filter(in_course)
        .group(Progress::enrollment_id)
        .select((
            Progress::enrollment_id,
            sum(Progress::points),
            rank().over(by_total()),
            dense_rank().over(by_total()),
        ))
        .order((sum(Progress::points).desc(), Progress::enrollment_id))
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(|r| json!({"enrollment": r.0.into_inner(), "total": r.1, "rank": r.2, "dense_rank": r.3})).collect::<Vec<_>>())
}

/// L08 top_per_module: the best two scores of each module of course 1 (row_number per partition).
async fn l08(db: &Db) -> Value {
    type Row = (Id<Module>, Id<Enrollment>, i32, i64);
    let rows: Vec<Row> = Progress::filter(Progress::module_id.in_list([mid(1), mid(2), mid(3)]))
        .select((
            Progress::module_id,
            Progress::enrollment_id,
            Progress::points,
            row_number().over(
                Window::new()
                    .partition_by(Progress::module_id)
                    .order((Progress::points.desc(), Progress::enrollment_id)),
            ),
        ))
        .order((
            Progress::module_id,
            Progress::points.desc(),
            Progress::enrollment_id,
        ))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .filter(|r| r.3 <= 2)
        .map(|r| json!([r.0.into_inner(), r.1.into_inner(), r.2, r.3]))
        .collect::<Vec<_>>())
}

/// Complete an enrollment and issue its certificate in one transaction, or report why not.
async fn complete(db: &Db, enrollment: i64) -> Result<Value> {
    db.transaction(async |tx| {
        let e = Enrollment::filter(Enrollment::id.eq(eid(enrollment)))
            .sole(tx)
            .await?;
        if e.status == "completed" {
            return Ok(json!({"result": "already"}));
        }
        let modules = Module::filter(Module::course_id.eq(e.course_id))
            .order(Module::id)
            .all(tx)
            .await?;
        let done: Vec<(Id<Module>, i32)> = Progress::filter(Progress::enrollment_id.eq(e.id))
            .select((Progress::module_id, Progress::points))
            .all(tx)
            .await?;
        let missing: Vec<i64> = modules
            .iter()
            .filter(|m| {
                !done
                    .iter()
                    .any(|d| d.0 == m.id && i64::from(d.1) * 100 >= i64::from(m.max_points) * 60)
            })
            .map(|m| m.id.into_inner())
            .collect();
        if !missing.is_empty() {
            return Ok(json!({"result": "incomplete", "missing": missing}));
        }
        let (id, course, user) = (e.id, e.course_id, e.user_id);
        e.change()
            .set(Enrollment::status, "completed")
            .set(Enrollment::completed_at, now())
            .update(tx)
            .await?;
        let code = format!("CERT-{}-{}", course.into_inner(), user.into_inner());
        Certificate::new()
            .set(Certificate::enrollment_id, id)
            .set(Certificate::code, code.clone())
            .set(Certificate::issued_at, now())
            .create(tx)
            .await?;
        Ok(json!({"result": "completed", "code": code}))
    })
    .await
}

/// L09 complete_with_certificate.
async fn l09(db: &Db) -> Value {
    let mut out = vec![];
    for e in [10, 2, 10, 1] {
        out.push(complete(db, e).await.unwrap());
    }
    let certs: Vec<(Id<Enrollment>, String)> = Certificate::query()
        .order(Certificate::id)
        .select((Certificate::enrollment_id, Certificate::code))
        .all(db)
        .await
        .unwrap();
    json!({"results": out, "certificates": certs.iter().map(|c| json!([c.0.into_inner(), c.1])).collect::<Vec<_>>()})
}

/// L10 certificate_rollback: a clashing certificate code rolls the completion back with it.
async fn l10(db: &Db) -> Value {
    let attempt: Result<()> = db
        .transaction(async |tx| {
            let e = Enrollment::filter(Enrollment::id.eq(eid(5)))
                .sole(tx)
                .await?;
            e.change()
                .set(Enrollment::status, "completed")
                .set(Enrollment::completed_at, now())
                .update(tx)
                .await?;
            Certificate::new()
                .set(Certificate::enrollment_id, eid(5))
                .set(Certificate::code, "CERT-1-1")
                .set(Certificate::issued_at, now())
                .create(tx)
                .await?;
            Ok(())
        })
        .await;
    let e = Enrollment::filter(Enrollment::id.eq(eid(5)))
        .sole(db)
        .await
        .unwrap();
    let n = Certificate::query().count(db).await.unwrap();
    json!({"error": attempt.err().map(|e| e.label()), "status": e.status, "completed_at": e.completed_at.map(|t| t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()), "certificates": n})
}

async fn chain(db: &Db, start: i64, upward: bool, distinct: bool) -> Vec<Id<Course>> {
    let base =
        || Course::filter(Course::id.eq(cid(start))).select((Course::id, Course::prerequisite_id));
    macro_rules! walk {
        ($join:expr) => {
            if distinct {
                Query::<Lineage>::recursive_cte_distinct(base(), |l| {
                    l.join_on::<Course, _, _>($join)
                        .select((Course::id, Course::prerequisite_id))
                })
            } else {
                Query::<Lineage>::recursive_cte(base(), |l| {
                    l.join_on::<Course, _, _>($join)
                        .select((Course::id, Course::prerequisite_id))
                })
            }
        };
    }
    let line = if upward {
        walk!(Lineage::prerequisite_id.eq(Course::id))
    } else {
        walk!(Course::prerequisite_id.eq(Lineage::id))
    };
    Course::query()
        .with_cte(&line)
        .filter(Course::id.in_query(Lineage::query().select(Lineage::id)))
        .order(Course::id)
        .select(Course::id)
        .all(db)
        .await
        .unwrap()
}

/// L11 prerequisite_chain: ancestors of course 4 and descendants of course 1.
async fn l11(db: &Db) -> Value {
    let up = chain(db, 4, true, false).await;
    let down = chain(db, 1, false, false).await;
    json!({"ancestors_of_systems": slugs(db, up).await, "descendants_of_intro": slugs(db, down).await})
}

/// L12 eligibility: the prerequisites of course 4 a user has not completed yet.
async fn l12(db: &Db) -> Value {
    let required = chain(db, 4, true, false).await;
    let mut out = vec![];
    for user in [1, 3, 5] {
        let done: Vec<Id<Course>> = Enrollment::filter(Enrollment::user_id.eq(Id::new(user)))
            .filter(Enrollment::status.eq("completed"))
            .select(Enrollment::course_id)
            .all(db)
            .await
            .unwrap();
        let missing: Vec<Id<Course>> = required
            .iter()
            .copied()
            .filter(|c| c.into_inner() != 4 && !done.contains(c))
            .collect();
        out.push(json!({"user": user, "missing": slugs(db, missing).await}));
    }
    json!(out)
}

/// L13 prerequisite_cycle: a cycle in the data ends the distinct walk; a plain walk would not.
async fn l13(db: &Db) -> Value {
    let c1 = Course::filter(Course::id.eq(cid(1)))
        .sole(db)
        .await
        .unwrap();
    c1.change()
        .set(Course::prerequisite_id, Some(cid(3)))
        .update(db)
        .await
        .unwrap();
    let seen = chain(db, 1, true, true).await;
    json!(seen.iter().map(|c| c.into_inner()).collect::<Vec<_>>())
}

/// L14 completion_stats: enrollments per course, with conditional counts.
async fn l14(db: &Db) -> Value {
    type Row = (Id<Course>, i64, i64, i64);
    let rows: Vec<Row> = Enrollment::query()
        .group(Enrollment::course_id)
        .select((
            Enrollment::course_id,
            count(),
            count().filter(Enrollment::status.eq("completed")),
            count().filter(Enrollment::status.eq("active")),
        ))
        .order(Enrollment::course_id)
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(|r| json!({"course": r.0.into_inner(), "enrollments": r.1, "completed": r.2, "active": r.3})).collect::<Vec<_>>())
}
