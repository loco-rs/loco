// finder_test.rb:1748 `Topic.fail_to_find_by_title(..)` raises `NoMethodError`. There is no method-name parser: a dynamic finder
// name that is not a function of the model does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

async fn find(db: &Db) -> Result<Option<Topic>> {
    Topic::fail_to_find_by_title("The First Topic", db).await
}

fn main() {}
