//! Joinsx2 steps K01..K08 (D2906).

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Assignment, Employee, Project};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "K01" => k01, "K02" => k02, "K03" => k03, "K04" => k04,
    "K05" => k05, "K06" => k06, "K07" => k07, "K08" => k08,
}

alias!(pub Manager = Employee as "managers_employees");

/// K01 a self-join through the manager: each employee with their manager's name.
async fn k01(db: &Db) -> Value {
    let rows: Vec<(String, String)> = Employee::query()
        .join_alias::<Manager, _, _>(Employee::manager)
        .order_by(Employee::id)
        .select((Employee::name, Manager::col(Employee::name)))
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// K02 the left self-join finds the employees with no manager.
async fn k02(db: &Db) -> Value {
    let rows: Vec<String> = Employee::query()
        .left_join_alias::<Manager, _, _>(Employee::manager)
        .filter(Manager::col(Employee::id).is_null())
        .order_by(Employee::id)
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// K03 employees whose manager is in another department.
async fn k03(db: &Db) -> Value {
    let rows: Vec<String> = Employee::query()
        .join_alias::<Manager, _, _>(Employee::manager)
        .filter(Employee::dept_id.ne(Manager::col(Employee::dept_id)))
        .order_by(Employee::id)
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// K04 a through join: employees with a project, where the project is named.
async fn k04(db: &Db) -> Value {
    let names: Vec<String> = Employee::query()
        .join(Employee::projects)
        .filter(Project::name.eq("alpha"))
        .order_by(Employee::id)
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    json!(names)
}

/// K05 a condition on the join table of a through: employees who lead a project.
async fn k05(db: &Db) -> Value {
    let names: Vec<String> = Employee::query()
        .join(Employee::assignments)
        .filter(Assignment::role.eq("lead"))
        .order_by(Employee::id)
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    json!(names)
}

/// K06 `joins + select + distinct`: the names of employees on any project, once each.
async fn k06(db: &Db) -> Value {
    let names: Vec<String> = Employee::query()
        .join(Employee::projects)
        .distinct()
        .order_by(Employee::name)
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    let rows = Employee::query()
        .join(Employee::projects)
        .count(db)
        .await
        .unwrap();
    json!({"names": names, "rows": rows})
}

/// K07 the scope of the joined model merged in: employees on an active project.
async fn k07(db: &Db) -> Value {
    let names: Vec<String> = Employee::query()
        .join(Employee::projects)
        .merge_joined(Project::live())
        .distinct()
        .order_by(Employee::name)
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    json!(names)
}

/// K08 a count grouped by a column of the joined table.
async fn k08(db: &Db) -> Value {
    let rows: Vec<(String, i64)> = Employee::query()
        .join(Employee::projects)
        .group_by(Project::name)
        .order_by(Project::name)
        .select((Project::name, count()))
        .all(db)
        .await
        .unwrap();
    json!(rows)
}
