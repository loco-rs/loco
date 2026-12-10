//! Joinsx2 (XJ, D2906): a self-join through a manager, a through with a condition on the join table.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateJoinsx2;

impl Change for CreateJoinsx2 {
    fn change(&self, s: &mut Schema) {
        s.create_table("depts", |t| {
            t.id();
            t.string("name").limit(10);
        });
        s.create_table("employees", |t| {
            t.id();
            t.string("name").limit(10);
            t.big_integer("manager_id").null();
            t.big_integer("dept_id");
            t.foreign_key("manager_id", "employees", "id");
            t.foreign_key("dept_id", "depts", "id");
        });
        s.create_table("projects", |t| {
            t.id();
            t.string("name").limit(10);
            t.boolean("active");
        });
        s.create_table("assignments", |t| {
            t.id();
            t.big_integer("employee_id");
            t.big_integer("project_id");
            t.string("role").limit(10);
            t.foreign_key("employee_id", "employees", "id");
            t.foreign_key("project_id", "projects", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261211000005, "create_joinsx2", CreateJoinsx2),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(employees: Employee)]
pub struct Dept {
    pub id: Id<Dept>,
    pub name: String,
}

#[model]
#[belongs_to(dept: Dept)]
#[belongs_to(manager: Employee, foreign_key = manager_id)]
#[has_many(reports: Employee, foreign_key = manager_id)]
#[has_many(assignments: Assignment)]
#[has_many(projects: Project, through = assignments, source = project)]
pub struct Employee {
    pub id: Id<Employee>,
    pub name: String,
    pub manager_id: Option<Id<Employee>>,
    pub dept_id: Id<Dept>,
}

#[model]
#[has_many(assignments: Assignment)]
pub struct Project {
    pub id: Id<Project>,
    pub name: String,
    pub active: bool,
}

impl Project {
    /// `scope :live, -> { where(active: true) }`.
    pub fn live() -> Query<Project> {
        Project::filter(Project::active.eq(true))
    }
}

#[model]
#[belongs_to(employee: Employee)]
#[belongs_to(project: Project)]
pub struct Assignment {
    pub id: Id<Assignment>,
    pub employee_id: Id<Employee>,
    pub project_id: Id<Project>,
    pub role: String,
}
