// finder_test.rb:1488 `Company.where(id: 2, dhh: true)` raises `StatementInvalid` (no column `dhh`). A condition is written on a
// column of the model, so a column the model does not have is not a name.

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

async fn malformed(db: &Db) -> Result<Option<Topic>> {
    Topic::filter(Topic::dhh.eq(true)).first().on(db).await
}

fn main() {}
// probe-expects: E0599
