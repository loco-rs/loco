//! Advquery (D1862): departments and employees in a management tree, plus the two common
//! table expressions the steps read (`rich`, `tree`).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateAdvquery;

impl Change for CreateAdvquery {
    fn change(&self, s: &mut Schema) {
        s.create_table("depts", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("employees", |t| {
            t.id();
            t.big_integer("dept_id");
            t.string("name").limit(20);
            t.string("role").limit(10);
            t.integer("salary");
            t.big_integer("manager_id").null();
            t.boolean("active");
            t.foreign_key("dept_id", "depts", "id");
            t.foreign_key("manager_id", "employees", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_advquery", CreateAdvquery),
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
pub struct Employee {
    pub id: Id<Employee>,
    pub dept_id: Id<Dept>,
    pub name: String,
    pub role: String,
    pub salary: i32,
    pub manager_id: Option<Id<Employee>>,
    pub active: bool,
}

/// `with(rich: Employee.where(..).select(:id))`.
#[model(table_name = "rich")]
pub struct Rich {
    #[primary_key]
    pub id: Id<Employee>,
}

/// `with_recursive(tree: [anchor, step])`.
#[model(table_name = "tree")]
pub struct Tree {
    #[primary_key]
    pub id: Id<Employee>,
    pub depth: i32,
}
