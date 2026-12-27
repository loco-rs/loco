// quoting_test.rb:180 `quote(Object.new)` raises `TypeError: can't quote Object`. A value in a
// condition is a typed operand: a type with no SQL representation does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

struct Object;

async fn find(db: &Db) -> Result<Vec<Topic>> {
    Topic::query().filter(Topic::title.eq(Object)).all().on(db).await
}

fn main() {}
