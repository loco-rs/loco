//! Migrations and models, written from the guide alone.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateDependentx;

impl Change for CreateDependentx {
    fn change(&self, s: &mut Schema) {
        s.create_table("companies", |t| {
            t.id();
            t.string("name").limit(16);
        });
        for (table, parent_col, extra) in [
            ("employees", "company_id", "name"),
            ("logos", "company_id", "label"),
            ("notes", "company_id", "body"),
            ("locks", "company_id", "label"),
            ("guards", "company_id", "label"),
            ("projects", "company_id", "name"),
        ] {
            s.create_table(table, |t| {
                t.id();
                t.big_integer(parent_col);
                t.string(extra).limit(16);
                t.foreign_key(parent_col, "companies", "id");
            });
        }
        s.create_table("memos", |t| {
            t.id();
            t.big_integer("company_id").null();
            t.string("body").limit(16);
            t.foreign_key("company_id", "companies", "id");
        });
        s.create_table("tasks", |t| {
            t.id();
            t.big_integer("project_id");
            t.string("name").limit(16);
            t.foreign_key("project_id", "projects", "id");
        });
        s.create_table("subtasks", |t| {
            t.id();
            t.big_integer("task_id");
            t.string("name").limit(16);
            t.foreign_key("task_id", "tasks", "id");
        });
        s.create_table("skills", |t| {
            t.id();
            t.string("name").limit(16);
        });
        s.create_table("assignments", |t| {
            t.id();
            t.big_integer("employee_id");
            t.big_integer("skill_id");
            t.foreign_key("employee_id", "employees", "id");
            t.foreign_key("skill_id", "skills", "id");
        });
        s.create_table("badges", |t| {
            t.id();
            t.big_integer("holder_id");
            t.string("label").limit(16);
            t.foreign_key("holder_id", "companies", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_dependentx", CreateDependentx),
    )
    .up()
    .await
    .expect("migrate");
}

/// Destroy callbacks, recorded as they run (the Ruby twin appends to a global array).
pub static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn log(event: String) {
    HISTORY.lock().expect("history").push(event);
}
pub fn take_history() -> Vec<String> {
    std::mem::take(&mut *HISTORY.lock().expect("history"))
}

macro_rules! logged {
    ($model:ident) => {
        impl Callbacks for $model {
            fn callbacks(chain: &mut Chain<Self>) {
                chain
                    .before_destroy_by(|row, by| {
                        log(format!(
                            "before:{}:{}:{by}",
                            stringify!($model),
                            row.id.get()
                        ));
                        Ok(())
                    })
                    .after_destroy(|row| {
                        log(format!("after:{}:{}", stringify!($model), row.id.get()));
                        Ok(())
                    });
            }
        }
    };
}

#[model(callbacks)]
#[has_many(employees: Employee, foreign_key = company_id, dependent = delete)]
#[has_one(logo: Logo, foreign_key = company_id, dependent = delete)]
#[has_many(projects: Project, foreign_key = company_id, dependent = delete)]
#[has_many(notes: Note, foreign_key = company_id, dependent = delete_all)]
#[has_many(memos: Memo, foreign_key = company_id, dependent = nullify)]
#[has_many(locks: Lock, foreign_key = company_id, dependent = restrict)]
#[has_many(guards: Guard, foreign_key = company_id, dependent = restrict_with_error)]
pub struct Company {
    pub id: Id<Company>,
    pub name: String,
}
logged!(Company);

#[model(callbacks)]
#[belongs_to(company: Company)]
#[has_many(assignments: Assignment, foreign_key = employee_id, dependent = delete)]
#[has_many(skills: Skill, through = assignments, source = skill)]
pub struct Employee {
    pub id: Id<Employee>,
    pub company_id: Id<Company>,
    pub name: String,
}
logged!(Employee);

#[model(callbacks)]
#[belongs_to(company: Company)]
pub struct Logo {
    pub id: Id<Logo>,
    pub company_id: Id<Company>,
    pub label: String,
}
logged!(Logo);

#[model]
#[belongs_to(company: Company)]
pub struct Note {
    pub id: Id<Note>,
    pub company_id: Id<Company>,
    pub body: String,
}

#[model]
#[belongs_to(company: Company, optional)]
pub struct Memo {
    pub id: Id<Memo>,
    pub company_id: Option<Id<Company>>,
    pub body: String,
}

#[model]
#[belongs_to(company: Company)]
pub struct Lock {
    pub id: Id<Lock>,
    pub company_id: Id<Company>,
    pub label: String,
}

#[model]
#[belongs_to(company: Company)]
pub struct Guard {
    pub id: Id<Guard>,
    pub company_id: Id<Company>,
    pub label: String,
}

#[model(callbacks)]
#[belongs_to(company: Company)]
#[has_many(tasks: Task, foreign_key = project_id, dependent = delete)]
pub struct Project {
    pub id: Id<Project>,
    pub company_id: Id<Company>,
    pub name: String,
}
logged!(Project);

#[model(callbacks)]
#[belongs_to(project: Project)]
#[has_many(subtasks: Subtask, foreign_key = task_id, dependent = delete)]
pub struct Task {
    pub id: Id<Task>,
    pub project_id: Id<Project>,
    pub name: String,
}
logged!(Task);

#[model(callbacks)]
#[belongs_to(task: Task)]
pub struct Subtask {
    pub id: Id<Subtask>,
    pub task_id: Id<Task>,
    pub name: String,
}
logged!(Subtask);

#[model]
#[has_many(assignments: Assignment, foreign_key = skill_id)]
pub struct Skill {
    pub id: Id<Skill>,
    pub name: String,
}

#[model(callbacks)]
#[belongs_to(employee: Employee)]
#[belongs_to(skill: Skill)]
pub struct Assignment {
    pub id: Id<Assignment>,
    pub employee_id: Id<Employee>,
    pub skill_id: Id<Skill>,
}
logged!(Assignment);

#[model(callbacks)]
#[belongs_to(holder: Company, foreign_key = holder_id, dependent = delete)]
pub struct Badge {
    pub id: Id<Badge>,
    pub holder_id: Id<Company>,
    pub label: String,
}
logged!(Badge);
