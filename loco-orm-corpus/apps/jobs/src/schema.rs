//! Migrations (Loco owns the schema, CONVENTIONS section 7) and the models for the jobs app.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateJobs;

impl Change for CreateJobs {
    fn change(&self, s: &mut Schema) {
        s.create_table("queues", |t| {
            t.id();
            t.string("name").limit(64);
            t.boolean("paused").default(false);
            t.integer("max_concurrency").null();
            t.timestamps();
            t.unique("name").name("ux_queues_name");
            t.check_constraint(
                "chk_queues_max_concurrency",
                "max_concurrency IS NULL OR max_concurrency > 0",
            );
        });
        s.create_table("batches", |t| {
            t.id();
            t.string("label").limit(128);
            t.integer("total_jobs").default(0);
            t.integer("pending_jobs").default(0);
            t.integer("failed_jobs").default(0);
            t.string("on_finish_class").limit(128).null();
            t.datetime("finished_at").null();
            t.timestamps();
        });
        s.create_table("jobs", |t| {
            t.id();
            t.bigint("queue_id");
            t.string("job_class").limit(128);
            t.jsonb("args");
            t.jsonb("result").null();
            t.small_integer("priority").default(0);
            t.string("status").limit(16).default("ready");
            t.datetime("run_at");
            t.integer("attempts").default(0);
            t.integer("max_attempts").default(25);
            t.string("locked_by").limit(128).null();
            t.datetime("locked_at").null();
            t.datetime("finished_at").null();
            t.text("last_error").null();
            t.string("idempotency_key").limit(128).null();
            t.string("concurrency_key").limit(128).null();
            t.bigint("batch_id").null();
            t.bigint("parent_job_id").null();
            t.string("legacy_queue_name").limit(64).null();
            t.integer("lock_version").default(0);
            t.timestamps();
            t.unique(&["queue_id", "idempotency_key"][..])
                .name("ux_jobs_idem");
            t.index(&["queue_id", "status", "priority", "run_at", "id"][..])
                .name("ix_jobs_claim");
            t.index(&["status", "finished_at"][..]).name("ix_jobs_finished");
            t.index("batch_id").name("ix_jobs_batch");
            t.index("parent_job_id").name("ix_jobs_parent");
            t.index(&["concurrency_key", "status"][..])
                .name("ix_jobs_concurrency");
            t.index("locked_by").name("ix_jobs_locked_by");
            t.foreign_key("queues").column("queue_id")
                .on_delete(OnDelete::Restrict);
            t.foreign_key("batches").column("batch_id")
                .on_delete(OnDelete::SetNull);
            t.foreign_key("jobs").column("parent_job_id")
                .on_delete(OnDelete::SetNull);
            t.check_constraint(
                "chk_jobs_status",
                "status IN ('blocked','scheduled','ready','claimed','succeeded','failed','discarded','cancelled')",
            );
            t.check_constraint("chk_jobs_attempts", "attempts >= 0");
            t.check_constraint("chk_jobs_max_attempts", "max_attempts >= 1");
        });
        s.create_table("job_executions", |t| {
            t.id();
            t.bigint("job_id");
            t.integer("attempt");
            t.string("worker_name").limit(128);
            t.datetime("started_at");
            t.datetime("finished_at").null();
            t.string("outcome").limit(16).default("running");
            t.string("error_class").limit(128).null();
            t.text("error_message").null();
            t.integer("duration_ms").null();
            t.unique(&["job_id", "attempt"][..]).name("ux_exec_attempt");
            t.index(&["worker_name", "outcome"][..])
                .name("ix_exec_worker");
            t.foreign_key("jobs")
                .column("job_id")
                .on_delete(OnDelete::Cascade);
            t.check_constraint(
                "chk_exec_outcome",
                "outcome IN ('running','ok','error','timeout')",
            );
        });
        s.create_table("workers", |t| {
            t.id();
            t.string("name").limit(128);
            t.string("hostname").limit(255);
            t.integer("pid");
            t.string("queues").limit(512);
            t.datetime("started_at");
            t.datetime("last_heartbeat_at");
            t.unique("name");
        });
        s.create_table("recurring_tasks", |t| {
            t.id();
            t.string("key").limit(64);
            t.string("job_class").limit(128);
            t.string("schedule").limit(64);
            t.jsonb("args");
            t.bigint("queue_id");
            t.boolean("enabled").default(true);
            t.datetime("last_enqueued_at").null();
            t.timestamps();
            t.unique("key");
            t.foreign_key("queues")
                .column("queue_id")
                .on_delete(OnDelete::Restrict);
        });
        s.create_table("recurring_executions", |t| {
            t.id();
            t.bigint("recurring_task_id");
            t.datetime("scheduled_at");
            t.bigint("job_id").null();
            t.timestamp("created_at");
            t.unique(&["recurring_task_id", "scheduled_at"][..])
                .name("ux_rec_tick");
            t.foreign_key("recurring_tasks")
                .column("recurring_task_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("jobs")
                .column("job_id")
                .on_delete(OnDelete::SetNull);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_jobs", CreateJobs),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Queue {
    pub id: Id<Queue>,
    pub name: String,
    pub paused: bool,
    pub max_concurrency: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Job {
    pub id: Id<Job>,
    pub queue_id: i64,
    pub job_class: String,
    pub args: serde_json::Value,
    pub result: Option<serde_json::Value>,
    pub priority: i16,
    pub status: String,
    pub run_at: NaiveDateTime,
    pub attempts: i32,
    pub max_attempts: i32,
    pub locked_by: Option<String>,
    pub locked_at: Option<NaiveDateTime>,
    pub finished_at: Option<NaiveDateTime>,
    pub last_error: Option<String>,
    pub idempotency_key: Option<String>,
    pub concurrency_key: Option<String>,
    pub batch_id: Option<i64>,
    pub parent_job_id: Option<Id<Job>>,
    pub legacy_queue_name: Option<String>,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Worker {
    pub id: Id<Worker>,
    pub name: String,
    pub hostname: String,
    pub pid: i32,
    pub queues: String,
    pub started_at: NaiveDateTime,
    pub last_heartbeat_at: NaiveDateTime,
}

#[model]
pub struct Batch {
    pub id: Id<Batch>,
    pub label: String,
    pub total_jobs: i32,
    pub pending_jobs: i32,
    pub failed_jobs: i32,
    pub on_finish_class: Option<String>,
    pub finished_at: Option<NaiveDateTime>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(job: Job)]
pub struct JobExecution {
    pub id: Id<JobExecution>,
    pub job_id: Id<Job>,
    pub attempt: i32,
    pub worker_name: String,
    pub started_at: NaiveDateTime,
    pub finished_at: Option<NaiveDateTime>,
    pub outcome: String,
    pub error_class: Option<String>,
    pub error_message: Option<String>,
    pub duration_ms: Option<i32>,
}

#[model]
pub struct RecurringTask {
    pub id: Id<RecurringTask>,
    #[column(name = "key")]
    pub task_key: String,
    pub job_class: String,
    pub schedule: String,
    pub args: serde_json::Value,
    pub queue_id: i64,
    pub enabled: bool,
    pub last_enqueued_at: Option<NaiveDateTime>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct RecurringExecution {
    pub id: Id<RecurringExecution>,
    pub recurring_task_id: i64,
    pub scheduled_at: NaiveDateTime,
    pub job_id: Option<i64>,
    pub created_at: Timestamp,
}
