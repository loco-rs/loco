// base_test.rb:1238 `Topic.find("123456 OR id > 0")` raises RecordNotFound (or StatementInvalid).
// A key is an `Id<Topic>`, not text, so a string that is not a key does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn find(tx: &Transaction<'_>) -> Result<Topic> {
    Topic::find("123456 OR id > 0").on(tx).await
}

fn main() {}
