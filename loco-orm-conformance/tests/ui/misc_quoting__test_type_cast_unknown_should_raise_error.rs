// quoting_test.rb:243 `type_cast(Class.new.new)` raises `TypeError`. Writing a value of a type
// with no column mapping does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

struct Unknown;

async fn write(db: &Db) -> Result<Topic> {
    Topic::new().set(Topic::title, Unknown).create().on(db).await
}

fn main() {}
