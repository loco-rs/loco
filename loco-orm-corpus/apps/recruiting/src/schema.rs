//! Recruiting (KPI 17 round, D1040): migrations and models. Candidates, jobs (counter cache of
//! applications), applications, skills (habtm), interviews.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateRecruiting;

impl Change for CreateRecruiting {
    fn change(&self, s: &mut Schema) {
        s.create_table("candidates", |t| {
            t.id();
            t.string("name").limit(60);
            t.string("email").limit(80);
            t.enum_text(
                "stage",
                [
                    "applied",
                    "screening",
                    "interview",
                    "offer",
                    "hired",
                    "rejected",
                ],
            );
            t.integer("score").null();
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("email");
        });
        s.create_table("jobs", |t| {
            t.id();
            t.string("title").limit(60);
            t.string("dept").limit(20);
            t.integer("applications_count").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("applications", |t| {
            t.id();
            t.big_integer("candidate_id");
            t.big_integer("job_id");
            t.string("status").limit(12);
            t.integer("rating").null();
            t.timestamp("applied_at");
            t.index(&["job_id"][..]);
            t.foreign_key("candidate_id", "candidates", "id");
            t.foreign_key("job_id", "jobs", "id");
        });
        s.create_table("skills", |t| {
            t.id();
            t.string("name").limit(30);
            t.unique("name");
        });
        s.create_join_table("candidates", "skills", |t| {
            t.index(["skill_id", "candidate_id"]);
        });
        s.create_table("interviews", |t| {
            t.id();
            t.big_integer("application_id");
            t.integer("round");
            t.integer("points");
            t.foreign_key("application_id", "applications", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000001, "create_recruiting", CreateRecruiting),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(applications: Application, counter_cache = applications_count)]
#[has_many(candidates: Candidate, through = applications, source = candidate)]
pub struct Job {
    pub id: Id<Job>,
    pub title: String,
    pub dept: String,
    pub applications_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[has_many(applications: Application)]
#[has_and_belongs_to_many(skills: Skill, join_table = "candidates_skills")]
pub struct Candidate {
    pub id: Id<Candidate>,
    pub name: String,
    pub email: String,
    pub stage: String,
    pub score: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(candidate: Candidate)]
#[belongs_to(job: Job, counter_cache = applications_count)]
#[has_many(interviews: Interview)]
pub struct Application {
    pub id: Id<Application>,
    pub candidate_id: Id<Candidate>,
    pub job_id: Id<Job>,
    pub status: String,
    pub rating: Option<i32>,
    pub applied_at: Timestamp,
}

#[model]
#[has_and_belongs_to_many(candidates: Candidate, join_table = "candidates_skills")]
pub struct Skill {
    pub id: Id<Skill>,
    pub name: String,
}

#[model]
#[belongs_to(application: Application)]
pub struct Interview {
    pub id: Id<Interview>,
    pub application_id: Id<Application>,
    pub round: i32,
    pub points: i32,
}
