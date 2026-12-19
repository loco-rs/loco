// strict_loading_test.rb:311 a developer loaded `strict_loading.includes(:firms)` raises `StrictLoadingViolationError` on `dev.contracts.first` and `dev.ship`.
// A relation is read only from a record loaded with it: `ship` was not asked for with `.includes(..)`, so it does not compile.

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
    let dev = Developer::query().includes(Developer::contracts).first().on(db).await?.unwrap();
    let _ = dev.ship();
    Ok(())
}

fn main() {}
