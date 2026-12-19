// eager_test.rb:1537 `Author.preload(10)` raises `ArgumentError` ("Association names must be Symbol or String, got: Integer"). `includes` takes a relation, so an
// integer is not one.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

async fn load(db: &Db) -> Result<Vec<Author>> {
    Author::query().includes(10).all().on(db).await
}

fn main() {}
