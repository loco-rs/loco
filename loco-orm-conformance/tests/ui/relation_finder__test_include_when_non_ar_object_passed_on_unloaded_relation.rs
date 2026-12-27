// finder_test.rb:454 `Customer.where(name: "David").include?("I'm not an AR object")` answers false without a query. A relation is
// asked about a record by key; a string is not an `Id<Topic>`.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn include(db: &Db) -> Result<bool> {
    Topic::filter(Topic::title.eq("David")).filter(Topic::id.eq("I'm not an AR object")).exists().on(db).await
}

fn main() {}
