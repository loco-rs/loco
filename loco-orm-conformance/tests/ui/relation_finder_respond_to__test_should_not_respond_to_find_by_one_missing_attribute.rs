// finder_respond_to_test.rb:45 `assert_not_respond_to Topic, :find_by_undertitle`. There is no `respond_to?`: a function the model does not
// have is not callable, which rustc reports.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

async fn find(db: &Db) -> Result<Option<Topic>> {
    Topic::find_by_undertitle("The First Topic!", db).await
}

fn main() {}
