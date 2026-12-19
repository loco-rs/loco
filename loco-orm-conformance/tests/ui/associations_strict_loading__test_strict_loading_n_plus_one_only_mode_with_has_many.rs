// strict_loading_test.rb:42 in `n_plus_one_only` mode `developer.projects.detect { .. }.firm` raises `StrictLoadingViolationError`: the projects
// load, but each project is strict about its own relations. A project read from `dev.projects()` carries no `firm()` reader: the nested read must be
// asked for with `.includes((Developer::projects, Project::firm))`, so the lazy read the Rails test provokes does not compile.

use loco_orm::prelude::*;

#[model(table_name = "developers")]
#[has_many(projects: Project)]
pub struct Developer {
    pub id: Id<Developer>,
}

#[model(table_name = "projects")]
#[belongs_to(firm: Firm)]
pub struct Project {
    pub id: Id<Project>,
    pub firm_id: Option<Id<Firm>>,
}

#[model(table_name = "companies")]
pub struct Firm {
    pub id: Id<Firm>,
}

async fn lazy(db: &Db) -> Result<()> {
    let dev = Developer::query().includes(Developer::projects).first().on(db).await?.unwrap();
    let _ = dev.projects()[0].firm();
    Ok(())
}

fn main() {}

// probe-expects: E0599
