// has_many_associations_test.rb:1070 `Developer.new.projects.create!` raises `RecordNotSaved` ("You cannot call create unless the parent is saved"). A habtm
// writer is reached from a stored record with a key: a `NewDeveloper` builder has no `assoc`.

use loco_orm::prelude::*;

#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: Project, join_table = "developers_projects")]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: Option<String>,
}

#[model(table_name = "projects")]
pub struct Project {
    pub id: Id<Project>,
}

async fn create(db: &Db) -> Result<Project> {
    Developer::new().set(Developer::name, "Aredridel").assoc(Developer::projects).create(Project::new(), db).await
}

fn main() {}
// probe-expects: E0599
