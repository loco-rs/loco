// finder_respond_to_test.rb:49 `assert_not_respond_to Topic, :fail_to_find_by_title` (and `find_by_title?`, `find_or_create_by_title?`).
// A name that is not a function of the model does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

async fn find(db: &Db) -> Result<Option<Topic>> {
    Topic::find_by_title_q("The First Topic", db).await
}

fn main() {}
