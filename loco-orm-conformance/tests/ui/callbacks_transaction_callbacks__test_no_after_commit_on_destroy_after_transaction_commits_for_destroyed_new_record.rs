// transaction_callbacks_test.rb:207 `new_record.destroy` on a record that was never saved fires no
// `after_commit`. A record not yet created is a `NewTopic` builder: it has no `delete` to call.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn destroy(db: &Db) -> Result<()> {
    Topic::new().set(Topic::title, "New topic").destroy(db).await
}

fn main() {}
// probe-expects: E0599
