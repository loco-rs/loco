//! Workflow (D1836): migrations and models. Enums, optimistic locking, nested attributes, callbacks.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateWorkflow;

impl Change for CreateWorkflow {
    fn change(&self, s: &mut Schema) {
        s.create_table("projects", |t| {
            t.id();
            t.string("name").limit(30);
            t.enum_text("status", ["draft", "active", "archived"]);
            t.integer("priority").default(0);
            t.lock_version();
            t.timestamps();
        });
        s.create_table("tasks", |t| {
            t.id();
            t.big_integer("project_id");
            t.string("title").limit(40);
            t.enum_text("state", ["todo", "doing", "done"]);
            t.integer("hours").default(0);
            t.timestamps();
            t.index(&["project_id"][..]);
            t.foreign_key("project_id", "projects", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000003, "create_workflow", CreateWorkflow),
    )
    .up()
    .await
    .expect("migrate");
}

/// What the callbacks saw, in order; a step clears it first and reads it last.
pub static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn ev(name: &str) {
    LOG.lock().unwrap().push(name.to_owned());
}

pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[db_enum(text)]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Active,
    Archived,
}

#[db_enum(text)]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Todo,
    Doing,
    Done,
}

fn blank_title(p: &TaskParams) -> bool {
    p.title.as_deref().is_none_or(|t| t.trim().is_empty())
}

#[model(callbacks, params)]
#[has_many(tasks: Task, dependent = delete, nested(allow_destroy, limit = 4, reject_if = blank_title))]
pub struct Project {
    pub id: Id<Project>,
    #[validate(length(minimum = 1))]
    pub name: String,
    pub status: Status,
    #[column(default)]
    pub priority: i32,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Project {
    fn callbacks(chain: &mut Chain<Self>) {
        // `has_many :tasks` (autosave) is declared before the callbacks: its autosave runs first among the after_* ones.
        // `has_many :tasks` (autosave) is declared before the callbacks: its autosave runs first among the after_* ones.
        chain.commit_in_reverse_order();
        chain
            .autosave(Project::tasks)
            .dependents()
            .before_validation(|_| {
                ev("P.before_validation");
                Ok(())
            })
            .after_validation(|_| {
                ev("P.after_validation");
                Ok(())
            })
            .before_save(|_| {
                ev("P.before_save");
                Ok(())
            })
            .before_create(|_| {
                ev("P.before_create");
                Ok(())
            })
            .before_update(|_| {
                ev("P.before_update");
                Ok(())
            })
            .after_create(|_| {
                ev("P.after_create");
                Ok(())
            })
            .after_update(|_| {
                ev("P.after_update");
                Ok(())
            })
            .after_save(|_| {
                ev("P.after_save");
                Ok(())
            })
            .before_destroy(|_| {
                ev("P.before_destroy");
                Ok(())
            })
            .after_destroy(|_| {
                ev("P.after_destroy");
                Ok(())
            })
            .after_commit_on(&[Op::Create], |_, _| ev("P.commit_create"))
            .after_commit(|_, _| ev("P.commit_any"))
            .after_rollback(|_, _| ev("P.rollback"));
    }
}

#[model(callbacks, params)]
#[belongs_to(project: Project)]
pub struct Task {
    pub id: Id<Task>,
    pub project_id: Id<Project>,
    pub title: String,
    pub state: State,
    #[column(default)]
    #[validate(range(min = 0))]
    pub hours: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Task {
    fn callbacks(chain: &mut Chain<Self>) {
        // The recording ran ActiveRecord with its own default: commit callbacks in reverse.
        chain.commit_in_reverse_order();
        chain
            .before_save(|_| {
                ev("T.before_save");
                Ok(())
            })
            .after_save(|_| {
                ev("T.after_save");
                Ok(())
            })
            .before_destroy(|_| {
                ev("T.before_destroy");
                Ok(())
            })
            .after_destroy(|_| {
                ev("T.after_destroy");
                Ok(())
            })
            .after_commit(|_, _| ev("T.commit"))
            .after_rollback(|_, _| ev("T.rollback"));
    }
}
