//! Timekeeper (XF, D1844): projects, tasks, comments (touch chain), events (precision, date, time), logs.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTimekeeper;

impl Change for CreateTimekeeper {
    fn change(&self, s: &mut Schema) {
        s.create_table("projects", |t| {
            t.id();
            t.string("name").limit(20);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("tasks", |t| {
            t.id();
            t.big_integer("project_id");
            t.string("name").limit(20);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.foreign_key("project_id", "projects", "id");
        });
        s.create_table("comments", |t| {
            t.id();
            t.big_integer("task_id");
            t.string("body").limit(20);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.foreign_key("task_id", "tasks", "id");
        });
        s.create_table("events", |t| {
            t.id();
            t.string("name").limit(20);
            t.timestamp("starts_at");
            t.timestamp("starts_at0").precision(0);
            t.date("on_date").null();
            t.time("at_time").null();
            t.timestamp("seen_at").null();
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("logs", |t| {
            t.id();
            t.string("msg").limit(20);
            t.timestamp("created_at").null();
            t.timestamp("updated_at").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000005, "create_timekeeper", CreateTimekeeper),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(tasks: Task)]
pub struct Project {
    pub id: Id<Project>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(project: Project, touch)]
#[has_many(comments: Comment)]
pub struct Task {
    pub id: Id<Task>,
    pub project_id: Id<Project>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(task: Task, touch)]
pub struct Comment {
    pub id: Id<Comment>,
    pub task_id: Id<Task>,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Event {
    pub id: Id<Event>,
    pub name: String,
    pub starts_at: Timestamp,
    #[column(precision = 0)]
    pub starts_at0: Timestamp,
    pub on_date: Option<Date>,
    pub at_time: Option<Time>,
    pub seen_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Log {
    pub id: Id<Log>,
    pub msg: String,
    #[timestamp(none)]
    pub created_at: Option<Timestamp>,
    #[timestamp(none)]
    pub updated_at: Option<Timestamp>,
}
