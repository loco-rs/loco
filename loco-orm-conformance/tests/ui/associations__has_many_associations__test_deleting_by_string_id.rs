// has_many_associations_test.rb:1788 `.delete("1")` removes the record whose id is that string. `delete` takes a `&` of the target model, so a string id does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "developers")]
#[has_many(projects: Project)]
pub struct Developer {
    pub id: Id<Developer>,
}

#[model(table_name = "projects")]
pub struct Project {
    pub id: Id<Project>,
    pub developer_id: Option<Id<Developer>>,
}

async fn delete(david: Developer, db: &Db) -> Result<u64> {
    david.assoc(Developer::projects).delete(&"1").on(db).await
}

fn main() {}
