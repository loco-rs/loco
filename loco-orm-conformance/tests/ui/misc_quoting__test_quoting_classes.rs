// quoting_test.rb:176 `quote(Object)` answers `'Object'`: Rails quotes a class by its name. A
// condition's value is a `SqlType`; a type (here `std::any::TypeId`'s owner, a unit struct) is not
// one, so rustc rejects it.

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
