// finder_test.rb:1760 `Topic.find_by_title_and_author_name("The First Topic")` raises `ArgumentError`. There is no `find_by_<a>_and_<b>`
// method; the two columns are two conditions of `find_by`, and a call that names the method does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

async fn find(db: &Db) -> Result<Option<Topic>> {
    Topic::find_by_title_and_author_name(Topic::title.eq("The First Topic"), db).await
}

fn main() {}
