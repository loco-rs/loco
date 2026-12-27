// calculations_test.rb:1065 `Topic.pluck(topics: [:non_existent])` raises `StatementInvalid`. A plucked column is a field of the
// model, so a column the model does not have is not a name.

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

async fn pluck(db: &Db) -> Result<Vec<Option<String>>> {
    Topic::query().select(Topic::non_existent).all(db).await
}

fn main() {}
// probe-expects: E0599
