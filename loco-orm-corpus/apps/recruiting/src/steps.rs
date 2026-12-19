//! Recruiting steps R01..R10 (KPI 17 round, D1040): habtm writes, counter cache, window rank,
//! group/having, find_or_create_by, through with distinct, nulls last, upsert, subquery bulk update,
//! joined sums. Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use chrono::{TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Application, Candidate, Interview, Job, Skill};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("R01", |db| Box::pin(r01(db))),
    ("R02", |db| Box::pin(r02(db))),
    ("R03", |db| Box::pin(r03(db))),
    ("R04", |db| Box::pin(r04(db))),
    ("R05", |db| Box::pin(r05(db))),
    ("R06", |db| Box::pin(r06(db))),
    ("R07", |db| Box::pin(r07(db))),
    ("R08", |db| Box::pin(r08(db))),
    ("R09", |db| Box::pin(r09(db))),
    ("R10", |db| Box::pin(r10(db))),
];

fn now() -> Timestamp {
    Utc.with_ymd_and_hms(2025, 1, 1, 0, 30, 0).unwrap()
}

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

async fn job_counts(db: &Db) -> Value {
    let rows: Vec<(Id<Job>, i32)> = Job::query()
        .order(Job::id)
        .select((Job::id, Job::applications_count))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(i, n)| json!([i.into_inner(), n]))
            .collect(),
    )
}

/// recruiting.01 habtm_attach_detach: skills of a candidate, then who has a skill.
async fn r01(db: &Db) -> Value {
    let cy = Candidate::find(3, db).await.unwrap();
    let sql = Skill::find(2, db).await.unwrap();
    let python = Skill::find(4, db).await.unwrap();
    let figma = Skill::find(3, db).await.unwrap();
    cy.assoc(Candidate::skills).push(&sql, db).await.unwrap();
    cy.assoc(Candidate::skills).push(&python, db).await.unwrap();
    cy.assoc(Candidate::skills)
        .delete(&figma, db)
        .await
        .unwrap();
    let mine: Vec<String> = cy
        .related(Candidate::skills)
        .order(Skill::name)
        .select(Skill::name)
        .all(db)
        .await
        .unwrap();
    let with_sql: Vec<String> = Candidate::query()
        .joins(Candidate::skills)
        .filter(Skill::name.eq("sql"))
        .order(Candidate::name)
        .select(Candidate::name)
        .all(db)
        .await
        .unwrap();
    let per_skill: Vec<(String, i64)> = Skill::query()
        .left_joins(Skill::candidates)
        .order(Skill::name)
        .group(Skill::name)
        .select((Skill::name, count_of(Candidate::id)))
        .all(db)
        .await
        .unwrap();
    json!({"cy": mine, "with_sql": with_sql,
           "per_skill": per_skill.iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>()})
}

/// recruiting.02 counter_cache: create and destroy applications, then corrupt and reset the counter.
async fn r02(db: &Db) -> Value {
    let a = Application::new()
        .set(Application::candidate_id, Id::from(3))
        .set(Application::job_id, Id::from(3))
        .set(Application::status, "open")
        .set(Application::applied_at, now())
        .create(db)
        .await
        .unwrap();
    let after_create = job_counts(db).await;
    Application::find(14, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let after_delete = job_counts(db).await;
    Job::filter(Job::id.eq(Id::from(1)))
        .change()
        .set(Job::applications_count, 99)
        .update_all(db)
        .await
        .unwrap();
    let corrupt = job_counts(db).await;
    Job::counters([Id::from(1)])
        .reset(Job::applications)
        .update(db)
        .await
        .unwrap();
    json!({"new_id": a.id.into_inner(), "create": after_create, "delete": after_delete,
           "corrupt": corrupt, "reset": job_counts(db).await})
}

/// recruiting.03 window_rank: rating rank inside each job.
async fn r03(db: &Db) -> Value {
    type Row = (Id<Job>, Id<Candidate>, Option<i32>, i64);
    let rows: Vec<Row> = Application::query()
        .filter(Application::rating.is_not_null())
        .select((
            Application::job_id,
            Application::candidate_id,
            Application::rating,
            rank().over(
                Window::new()
                    .partition_by(Application::job_id)
                    .order(Application::rating.desc()),
            ),
        ))
        .order((Application::job_id, Application::id))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(j, c, r, k)| json!([j.into_inner(), c.into_inner(), r, k]))
            .collect(),
    )
}

/// recruiting.04 group_having: jobs with at least two rated applications, with counts and total.
async fn r04(db: &Db) -> Value {
    let rows: Vec<(Id<Job>, i64, Option<i64>)> = Application::query()
        .filter(Application::rating.is_not_null())
        .order(Application::job_id)
        .group(Application::job_id)
        .having(count().ge(2))
        .select((Application::job_id, count(), sum(Application::rating)))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(j, n, s)| json!({"job": j.into_inner(), "n": n, "sum": s}))
            .collect(),
    )
}

/// recruiting.05 find_or_create_by: an existing email is found, a new one is created.
async fn r05(db: &Db) -> Value {
    let (ada, made_ada): (Candidate, bool) = Candidate::query()
        .find_or_create_by(
            Candidate::email.eq("ada@x.io"),
            Candidate::new()
                .set(Candidate::name, "Ada Dup")
                .set(Candidate::email, "ada@x.io")
                .set(Candidate::stage, "applied"),
            db,
        )
        .await
        .unwrap();
    let (zed, made_zed): (Candidate, bool) = Candidate::query()
        .find_or_create_by(
            Candidate::email.eq("zed@x.io"),
            Candidate::new()
                .set(Candidate::name, "Zed")
                .set(Candidate::email, "zed@x.io")
                .set(Candidate::stage, "applied"),
            db,
        )
        .await
        .unwrap();
    let total = Candidate::query().count(db).await.unwrap();
    json!({"ada": [ada.id.into_inner(), ada.name, made_ada],
           "zed": [zed.id.into_inner(), zed.name, made_zed, zed.stage, ts(&zed.created_at)], "total": total})
}

/// recruiting.06 through_distinct: candidates of a job through applications, and jobs that hired someone.
async fn r06(db: &Db) -> Value {
    let job = Job::find(1, db).await.unwrap();
    let names: Vec<String> = job
        .related(Job::candidates)
        .order(Candidate::name)
        .select(Candidate::name)
        .all(db)
        .await
        .unwrap();
    let hired: Vec<String> = Job::query()
        .joins(Job::candidates)
        .filter(Candidate::stage.eq("hired"))
        .distinct()
        .order(Job::title)
        .select(Job::title)
        .all(db)
        .await
        .unwrap();
    let multi: i64 = Candidate::query()
        .joins(Candidate::applications)
        .distinct()
        .select(Candidate::id)
        .count(db)
        .await
        .unwrap();
    json!({"job1": names, "hired_jobs": hired, "applicants": multi})
}

/// recruiting.07 nulls_last: candidates by score descending with unscored last, then ascending nulls first.
async fn r07(db: &Db) -> Value {
    let desc: Vec<String> = Candidate::query()
        .order((Candidate::score.desc().nulls_last(), Candidate::name))
        .select(Candidate::name)
        .all(db)
        .await
        .unwrap();
    let asc: Vec<String> = Candidate::query()
        .order((Candidate::score.asc().nulls_first(), Candidate::name))
        .select(Candidate::name)
        .all(db)
        .await
        .unwrap();
    json!({"desc": desc, "asc": asc})
}

/// recruiting.08 upsert: update an existing email in place, insert a new one.
async fn r08(db: &Db) -> Value {
    let t = now();
    Candidate::upsert(
        Candidate::new()
            .set(Candidate::name, "Ada B")
            .set(Candidate::email, "ada@x.io")
            .set(Candidate::stage, "offer")
            .set(Candidate::score, Some(99))
            .set(Candidate::created_at, t)
            .set(Candidate::updated_at, t),
    )
    .on_conflict(Candidate::email)
    .update_all_columns()
    .run(db)
    .await
    .unwrap();
    Candidate::upsert(
        Candidate::new()
            .set(Candidate::name, "Ida")
            .set(Candidate::email, "ida@x.io")
            .set(Candidate::stage, "applied")
            .set(Candidate::created_at, t)
            .set(Candidate::updated_at, t),
    )
    .on_conflict(Candidate::email)
    .update_all_columns()
    .run(db)
    .await
    .unwrap();
    let rows: Vec<Candidate> = Candidate::query()
        .order(Candidate::id)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|c| {
                json!([
                    c.id.into_inner(),
                    c.name,
                    c.stage,
                    c.score,
                    ts(&c.created_at)
                ])
            })
            .collect(),
    )
}

/// recruiting.09 subquery_bulk_update: promote candidates with a 9+ rating who are still in progress.
async fn r09(db: &Db) -> Value {
    let strong = Application::filter(Application::rating.ge(9)).select(Application::candidate_id);
    let n = Candidate::filter(
        Candidate::stage.in_list(["applied", "screening", "interview"])
            & Candidate::id.in_query(strong),
    )
    .change()
    .set(Candidate::stage, "offer")
    .update_all(db)
    .await
    .unwrap();
    let rows: Vec<Candidate> = Candidate::query()
        .order(Candidate::id)
        .all(db)
        .await
        .unwrap();
    json!({"updated": n,
           "rows": rows.iter().map(|c| json!([c.name, c.stage, ts(&c.updated_at)])).collect::<Vec<_>>()})
}

/// recruiting.10 interview_totals: points per candidate through the application, and who has none.
async fn r10(db: &Db) -> Value {
    let rows: Vec<(Id<Candidate>, Option<i64>, i64)> = Interview::query()
        .joins(Interview::application)
        .order(Application::candidate_id)
        .group(Application::candidate_id)
        .select((Application::candidate_id, sum(Interview::points), count()))
        .all(db)
        .await
        .unwrap();
    let none: Vec<String> = Candidate::filter(!Candidate::applications.exists())
        .order(Candidate::name)
        .select(Candidate::name)
        .all(db)
        .await
        .unwrap();
    let any = Application::filter(Application::id.eq(Id::from(1)))
        .exists(db)
        .await
        .unwrap();
    json!({"totals": rows.iter().map(|(c, s, n)| json!([c.into_inner(), s, n])).collect::<Vec<_>>(),
           "no_apps": none, "any": any})
}
