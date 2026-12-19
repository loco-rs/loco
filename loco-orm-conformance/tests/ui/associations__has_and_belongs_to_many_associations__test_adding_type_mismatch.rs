// has_and_belongs_to_many_associations_test.rb:197 `jamis.projects << 1` raises `AssociationTypeMismatch`. `push` takes a `&Project`, so an integer does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: Project, join_table = "developers_projects")]
pub struct Developer {
    pub id: Id<Developer>,
}

#[model(table_name = "projects")]
pub struct Project {
    pub id: Id<Project>,
}

async fn add(jamis: Developer, db: &Db) -> Result<()> {
    jamis.assoc(Developer::projects).push(&1).on(db).await
}

fn main() {}
