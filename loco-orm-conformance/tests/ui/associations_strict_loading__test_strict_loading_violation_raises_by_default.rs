// strict_loading_test.rb:667 `developer.strict_loading!` then `developer.audit_logs.to_a` raises `StrictLoadingViolationError` (the default
// `action_on_strict_loading_violation` is `:raise`). A relation not asked for with `.includes(..)` has no accessor, so the lazy read does not compile.

use loco_orm::prelude::*;

#[model(table_name = "developers")]
#[has_many(contracts: Contract)]
#[has_one(ship: Ship)]
#[has_and_belongs_to_many(projects: Project, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id")]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: Option<String>,
}

#[model(table_name = "contracts")]
#[belongs_to(developer: Developer)]
pub struct Contract {
    pub id: Id<Contract>,
    pub developer_id: Id<Developer>,
}

#[model(table_name = "ships")]
#[belongs_to(developer: Developer)]
pub struct Ship {
    pub id: Id<Ship>,
    pub developer_id: Option<Id<Developer>>,
}

#[model(table_name = "projects")]
pub struct Project {
    pub id: Id<Project>,
    pub name: Option<String>,
}

async fn lazy(db: &Db) -> Result<()> {
    let dev = Developer::query().first().on(db).await?.unwrap();
    let _ = dev.contracts();
    Ok(())
}

fn main() {}
// probe-expects: E0599
