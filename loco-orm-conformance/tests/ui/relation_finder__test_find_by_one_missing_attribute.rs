// finder_test.rb:1744 `Topic.find_by_undertitle(..)` raises `NoMethodError`. A finder names a column constant; `Topic::undertitle`
// does not exist, so the call does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

async fn find(db: &Db) -> Result<Option<Topic>> {
    Topic::find_by(Topic::undertitle.eq("The First Topic!")).on(db).await
}

fn main() {}
