// finder_test.rb:187 `Topic.find("1")` casts the string to the id 1. `find` takes an `Id<Topic>`, so a string id does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

async fn find(db: &Db) -> Result<Topic> {
    Topic::find("1").on(db).await
}

fn main() {}
